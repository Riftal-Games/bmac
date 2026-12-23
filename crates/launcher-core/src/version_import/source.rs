//! The folder a version is imported from: what is taken of it, and whether that is still what was looked at.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;
use rustix::io::Errno;

use super::{ImportError, ItemProblem, NotAVersion};
use crate::apk::MANIFEST_ENTRY;
use crate::apk::extract::{GAME_LIBRARY, GAME_PACKAGES, Limits, name};
use crate::apk::manifest::{self, MAX_MANIFEST_BYTES, ManifestError};
use crate::install::plain_name;

const ASSETS: &str = "assets";
const LIB: &str = "lib";
/// The folder of [`GAME_LIBRARY`].
const LIBRARIES: &str = "lib/arm64-v8a";

/// A file or folder to copy.
pub(super) struct Item {
    /// Its path in the source, `/`-separated, and in the copy.
    pub(super) path: String,
    stamp: Stamp,
}

impl Item {
    pub(super) fn len(&self) -> u64 {
        self.stamp.len
    }
}

/// What tells a file or folder from another one at its path, and from itself once written to. The kernel sets the
/// change time, so it moves even when a writer puts the modification time back.
#[derive(PartialEq, Eq)]
pub(super) struct Stamp {
    id: (u64, u64),
    len: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl From<&Metadata> for Stamp {
    fn from(meta: &Metadata) -> Self {
        Self {
            id: (meta.dev(), meta.ino()),
            len: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

pub(super) struct Source {
    root: PathBuf,
    /// Each after the folder it is in.
    folders: Vec<Item>,
    files: Vec<Item>,
}

impl Source {
    /// Reads the manifest in `root`, a canonical path, and returns the version's name with the source.
    pub(super) fn open(root: PathBuf) -> Result<(Self, String), ImportError> {
        let mut source = Self {
            root,
            folders: Vec::new(),
            files: Vec::new(),
        };
        let meta = source.look(MANIFEST_ENTRY, || NotAVersion::NoManifest.into())?;
        if !meta.is_file() {
            return Err(wrong_type(MANIFEST_ENTRY));
        }
        if meta.len() > MAX_MANIFEST_BYTES {
            let size = meta.len();
            return Err(NotAVersion::Manifest(ManifestError::TooLarge { size }).into());
        }
        let item = Item {
            path: MANIFEST_ENTRY.to_owned(),
            stamp: Stamp::from(&meta),
        };
        let mut bytes = Vec::new();
        source
            .open_file(&item)?
            .0
            .take(MAX_MANIFEST_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| read_error(MANIFEST_ENTRY, error))?;
        source.files.push(item);

        let info = manifest::parse(&bytes).map_err(NotAVersion::Manifest)?;
        if !GAME_PACKAGES.contains(&info.package()) {
            let package = info.package().to_owned();
            return Err(NotAVersion::NotAGame { package }.into());
        }
        if info.split().is_some() {
            return Err(NotAVersion::SplitManifest.into());
        }
        let name = info.version_name().ok_or(NotAVersion::NoVersionName)?;
        if !plain_name(name) {
            return Err(NotAVersion::BadVersionName.into());
        }
        Ok((source, name.to_owned()))
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn folders(&self) -> &[Item] {
        &self.folders
    }

    pub(super) fn files(&self) -> &[Item] {
        &self.files
    }

    /// Lists every file and folder to copy, refusing what cannot be. Opens no file.
    pub(super) fn plan(&mut self, limits: &Limits) -> Result<(), ImportError> {
        self.add_folder(LIB, || NotAVersion::NoGameLibrary.into())?;
        self.add_folder(LIBRARIES, || NotAVersion::NoGameLibrary.into())?;
        self.add_folder(ASSETS, || NotAVersion::NoAssets.into())?;
        let mut waiting = vec![LIBRARIES.to_owned(), ASSETS.to_owned()];
        // The manifest and the three folders above.
        let mut entries = 4;
        let mut total = self.files.iter().map(Item::len).sum::<u64>();
        while let Some(folder) = waiting.pop() {
            let listed = fs::read_dir(self.root.join(&folder));
            for entry in listed.map_err(|error| read_error(&folder, error))? {
                let entry = entry.map_err(|error| read_error(&folder, error))?;
                entries += 1;
                if entries > limits.max_entries {
                    return Err(ImportError::TooManyFiles {
                        limit: limits.max_entries,
                    });
                }
                let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
                let named = match entry.file_name().to_str() {
                    Some(_) => name::check(path.as_bytes()).map(|_| ()),
                    None => Err(name::NameProblem::NotUtf8),
                };
                named.map_err(|problem| ImportError::Item {
                    item: path.clone(),
                    problem: ItemProblem::Name(problem),
                })?;
                let meta = self.look(&path, || ImportError::Changed)?;
                let stamp = Stamp::from(&meta);
                if meta.is_dir() {
                    waiting.push(path.clone());
                    self.folders.push(Item { path, stamp });
                    continue;
                }
                if !meta.is_file() {
                    return Err(wrong_type(&path));
                }
                total = total.saturating_add(meta.len());
                if meta.len() > limits.max_entry_bytes {
                    return Err(ImportError::TooLarge {
                        limit: limits.max_entry_bytes,
                    });
                }
                if total > limits.max_total_bytes {
                    return Err(ImportError::TooLarge {
                        limit: limits.max_total_bytes,
                    });
                }
                self.files.push(Item { path, stamp });
            }
        }
        let has_library = self
            .files
            .iter()
            .any(|file| file.path == GAME_LIBRARY && file.len() > 0);
        if !has_library {
            return Err(NotAVersion::NoGameLibrary.into());
        }
        Ok(())
    }

    /// The bytes of the files to copy that are not on the volume `dev`.
    pub(super) fn bytes_off(&self, dev: u64) -> u64 {
        let off = self.files.iter().filter(|file| file.stamp.id.0 != dev);
        off.map(Item::len).sum()
    }

    /// `item`'s file, open for reading, and its metadata. Refuses one that is not the file that was looked at.
    pub(super) fn open_file(&self, item: &Item) -> Result<(File, Metadata), ImportError> {
        // Neither follows a link nor waits on a pipe that has taken the file's place.
        let file = OpenOptions::new()
            .read(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
            .open(self.root.join(&item.path))
            .map_err(|error| read_error(&item.path, error))?;
        let meta = file
            .metadata()
            .map_err(|error| read_error(&item.path, error))?;
        if !meta.is_file() || Stamp::from(&meta) != item.stamp {
            return Err(ImportError::Changed);
        }
        Ok((file, meta))
    }

    /// Whether all that was looked at is still there and as it was.
    pub(super) fn check_unchanged(&self) -> Result<(), ImportError> {
        for item in self.folders.iter().chain(&self.files) {
            let meta = fs::symlink_metadata(self.root.join(&item.path))
                .map_err(|error| read_error(&item.path, error))?;
            if Stamp::from(&meta) != item.stamp {
                return Err(ImportError::Changed);
            }
        }
        Ok(())
    }

    fn add_folder(
        &mut self,
        path: &str,
        missing: impl FnOnce() -> ImportError,
    ) -> Result<(), ImportError> {
        let meta = self.look(path, missing)?;
        if !meta.is_dir() {
            return Err(wrong_type(path));
        }
        self.folders.push(Item {
            path: path.to_owned(),
            stamp: Stamp::from(&meta),
        });
        Ok(())
    }

    /// The metadata of what is at `path`, refusing a link; `missing` when nothing is.
    fn look(
        &self,
        path: &str,
        missing: impl FnOnce() -> ImportError,
    ) -> Result<Metadata, ImportError> {
        match fs::symlink_metadata(self.root.join(path)) {
            Ok(meta) if meta.is_symlink() => Err(ImportError::Item {
                item: path.to_owned(),
                problem: ItemProblem::Symlink,
            }),
            Ok(meta) => Ok(meta),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(missing()),
            Err(error) => Err(read_error(path, error)),
        }
    }
}

fn wrong_type(path: &str) -> ImportError {
    ImportError::Item {
        item: path.to_owned(),
        problem: ItemProblem::WrongType,
    }
}

/// Something that was there before and is gone, or has become a link, is a change, not a failed read.
pub(super) fn read_error(item: &str, error: io::Error) -> ImportError {
    match Errno::from_io_error(&error) {
        Some(Errno::NOENT | Errno::NOTDIR | Errno::LOOP) => ImportError::Changed,
        _ => ImportError::Read {
            item: item.to_owned(),
            error,
        },
    }
}
