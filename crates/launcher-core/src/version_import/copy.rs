//! Writes the files of a [`Source`] into a temp folder beside the version folders.

use std::fs::{self, File, Permissions};
use std::io::{self, Read, Write};
use std::os::macos::fs::MetadataExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rustix::fs::{CWD, CloneFlags, fclonefileat, fsync};
use rustix::io::Errno;

use super::source::{Item, Source, read_error};
use super::{ImportError, ItemProblem, Step};

/// The permissions of a copied file. Its folders have the default ones, whatever the source's are.
pub(super) const FILE_MODE: u32 = 0o644;

const BUFFER_BYTES: usize = 1 << 20;

/// Copies what `source` lists into the empty folder `to`.
///
/// Nothing that could keep bmac from changing or deleting the copy comes along: no permissions, access control list or
/// file flag, of which Finder's lock is one.
pub(super) fn copy(
    source: &Source,
    to: &Path,
    reached: &mut dyn FnMut(Step),
) -> Result<(), ImportError> {
    for folder in source.folders() {
        fs::create_dir(to.join(&folder.path)).map_err(|error| create_error(folder, error))?;
    }
    let mut buffer = Vec::new();
    for file in source.files() {
        copy_file(source, file, &to.join(&file.path), &mut buffer)?;
        reached(Step::FileCopied);
    }
    // Asks the disk to keep what it was given before the rename that makes it a version. Not every volume can.
    let _ = File::open(to).and_then(|folder| folder.sync_all());
    Ok(())
}

fn copy_file(
    source: &Source,
    item: &Item,
    to: &Path,
    buffer: &mut Vec<u8>,
) -> Result<(), ImportError> {
    let (file, meta) = source.open_file(item)?;
    // A clone has the flags of its source, and one of them may forbid taking them off again.
    if meta.st_flags() == 0 {
        // Leaves the access control list behind.
        match fclonefileat(&file, CWD, to, CloneFlags::empty()) {
            Ok(()) => {
                return fs::set_permissions(to, Permissions::from_mode(FILE_MODE))
                    .map_err(ImportError::Write);
            }
            Err(errno @ (Errno::EXIST | Errno::NOSPC | Errno::DQUOT)) => {
                return Err(create_error(item, errno.into()));
            }
            // Another volume, one that cannot clone, or a file this user may read but not clone.
            Err(_) => {}
        }
    }
    let mut copy = File::create_new(to).map_err(|error| create_error(item, error))?;
    write_copy(item, file, &mut copy, buffer)?;
    fsync(&copy).map_err(|errno| ImportError::Write(errno.into()))
}

/// Writes all of `from`, which must have the length `item` had, to `to`.
pub(super) fn write_copy(
    item: &Item,
    mut from: impl Read,
    to: &mut impl Write,
    buffer: &mut Vec<u8>,
) -> Result<(), ImportError> {
    buffer.resize(BUFFER_BYTES, 0);
    let mut copied = 0;
    loop {
        let read = match from.read(buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(read_error(&item.path, error)),
        };
        copied += read as u64;
        // A file that grows as fast as it is read would never end.
        if copied > item.len() {
            return Err(ImportError::Changed);
        }
        to.write_all(&buffer[..read]).map_err(ImportError::Write)?;
    }
    if copied != item.len() {
        return Err(ImportError::Changed);
    }
    Ok(())
}

/// Only the import writes in the temp folder, so a name that is taken there is one the volume does not tell from
/// `item`'s: it differs only in case, say.
fn create_error(item: &Item, error: io::Error) -> ImportError {
    if error.kind() == io::ErrorKind::AlreadyExists {
        return ImportError::Item {
            item: item.path.clone(),
            problem: ItemProblem::Collision,
        };
    }
    ImportError::Write(error)
}

/// A temp folder that is removed when dropped, unless it was placed.
pub(super) struct TempDir {
    path: PathBuf,
    placed: bool,
}

impl TempDir {
    /// Named as `apk::extract` names its own, `.extract-<version>-<pid>-<n>`: the listing of versions skips it, and
    /// [`VersionsLock::remove_leftovers`](crate::install::VersionsLock::remove_leftovers) removes it once this process
    /// is gone.
    pub(super) fn create(versions: &Path, version: &str) -> io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        loop {
            let count = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = versions.join(format!(".extract-{version}-{pid}-{count}"));
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        placed: false,
                    });
                }
                // An extraction's in this process, or an earlier process's with the same pid.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Makes the temp folder the version folder `target`. Replaces nothing but an empty folder there.
    pub(super) fn place(mut self, target: &Path) -> io::Result<()> {
        fs::rename(&self.path, target)?;
        self.placed = true;
        Ok(())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.placed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
