//! Unpacks a world or pack file, a zip from anywhere, into a temp folder of the profile it is for.
//!
//! The zip is untrusted input, so [`unpack`] works in two passes, as [`crate::apk::extract`] does. The first checks
//! every entry without writing: its name, type, encryption and compression, and that no two entries land on one
//! file. How many there are is checked before they are loaded ([`directory`]). The second writes, holding the bytes it writes to [`Limits`]. Sizes the zip declares are never trusted for
//! that. No entry becomes a link, and the modes and times the zip gives are ignored.
//!
//! The temp folder is `<data dir>/profile-data/<profile id>/.import-<random>/`: outside `games/`, so the game never
//! sees half a world, and on the same volume, so an import can rename its content into place. It is removed when the
//! returned [`Unpacked`] is dropped, and on any error. One left behind by a bmac that was killed is removed by the
//! next [`unpack`] for the profile. Each holds an exclusive `flock` while in use, which that cleanup respects, so
//! two imports at once leave each other alone. The `.delete-<random>/` folders of [`super::delete()`] are made, locked
//! and cleaned up in the same way, as is the `profile-data/.duplicate-<random>/` of [`super::copy`].
//!
//! A linked `profile-data` or profile folder is refused. As in [`crate::apk::extract`], a process of the same user
//! could swap in a link after the check; such a process can write the user's files anyway.

mod directory;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rustix::fs::OFlags;
use zip::read::{ArchiveOffset, Config};
use zip::result::ZipError;
use zip::{CompressionMethod, ZipArchive, ZipReadOptions};

use super::ContentError;
use crate::apk::extract::{EntryProblem, S_IFDIR, S_IFLNK, S_IFMT, S_IFREG, name};
use crate::paths;

/// How a temp folder's name starts.
const TEMP_PREFIX: &str = ".import-";

/// How the name of a folder that a deleted item goes to starts.
const DELETE_PREFIX: &str = ".delete-";

/// How the name of the folder a profile's content is copied to starts.
const COPY_PREFIX: &str = ".duplicate-";

/// The folder macOS adds to zips for resource forks and Finder metadata.
const MACOS_METADATA_FOLDER: &str = "__MACOSX";

/// The file Finder leaves in folders it has shown.
pub(crate) const FINDER_FILE: &str = ".DS_Store";

const COPY_BUFFER: usize = 64 * 1024;

/// Bounds on what one archive may write, those it holds that are unpacked too included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Entries in the zip, skipped ones included. The folders made for them are held to the same number on their
    /// own, since one entry's name can call for hundreds.
    pub max_entries: u64,
    /// Bytes written to one file.
    pub max_file_bytes: u64,
    /// Bytes written to all files.
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 100_000,
            max_file_bytes: 1 << 30,
            max_total_bytes: 4 << 30,
        }
    }
}

/// An unpacked archive. Dropping it removes the temp folder with whatever is still in it.
#[derive(Debug)]
pub struct Unpacked {
    folder: TempFolder,
    used: Used,
}

/// What unpacking has taken of its [`Limits`] so far.
#[derive(Debug, Default)]
struct Used {
    entries: u64,
    folders: u64,
    files: u64,
    bytes: u64,
}

impl Unpacked {
    /// The temp folder, which holds the archive's files and folders. It may be renamed away, whole or in part.
    pub fn path(&self) -> &Path {
        &self.folder.path
    }

    /// Files written.
    pub fn files(&self) -> u64 {
        self.used.files
    }

    /// Bytes written to those files.
    pub fn bytes(&self) -> u64 {
        self.used.bytes
    }

    /// Unpacks the zip `file`, one of the files this archive held, into the empty folder `root` as [`unpack`] does.
    /// What it takes of `limits`, the ones this archive was unpacked with, adds to what is taken already.
    pub(super) fn unpack_inner(
        &mut self,
        file: &Path,
        root: &Path,
        limits: &Limits,
    ) -> Result<(), ArchiveError> {
        let (mut archive, plan) = open_and_plan(file, limits, &mut self.used)?;
        let used = &mut self.used;
        Output { root, limits, used }.write_all(&mut archive, &plan)
    }
}

/// A point an unpack has reached, where a test can get in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// Every entry is checked, and nothing is made for the profile yet.
    Checked,
    /// The profile is still there and its folder is about to be made, under the lock on the profiles.
    Found,
    /// The temp folder is made, and nothing is written to it yet.
    Made,
}

/// Unpacks the zip `file` into a new temp folder of the profile `profile_id`, making the profile's data folder if it
/// has none yet. `__MACOSX/` entries and `.DS_Store` files are checked like the rest, then left out.
pub fn unpack(
    data_dir: &Path,
    profile_id: &str,
    file: &Path,
    limits: &Limits,
) -> Result<Unpacked, ArchiveError> {
    unpack_with(data_dir, profile_id, file, limits, &mut |_| {})
}

/// [`unpack`], calling `reached` at each [`Step`].
pub(super) fn unpack_with(
    data_dir: &Path,
    profile_id: &str,
    file: &Path,
    limits: &Limits,
    reached: &mut dyn FnMut(Step),
) -> Result<Unpacked, ArchiveError> {
    super::known_profile(data_dir, profile_id)?;
    super::exists_unlinked(&data_dir.join(paths::PROFILE_DATA_DIR), "profile-data")?;
    let profile_folder = paths::profile_data_dir(data_dir, profile_id);
    if super::exists_unlinked(&profile_folder, "profile")? {
        remove_leftovers(&profile_folder);
    }

    let mut used = Used::default();
    let (mut archive, plan) = open_and_plan(file, limits, &mut used)?;
    reached(Step::Checked);

    // The first pass can take a while, and the profile's folder may only be made for a profile that still exists.
    let lock = super::lock_known_profile(data_dir, profile_id)?;
    reached(Step::Found);
    fs::create_dir_all(&profile_folder).map_err(ArchiveError::Write)?;
    let folder = TempFolder::create(&profile_folder, TEMP_PREFIX).map_err(ArchiveError::Write)?;
    drop(lock);
    reached(Step::Made);
    let mut output = Output {
        root: &folder.path,
        limits,
        used: &mut used,
    };
    output.write_all(&mut archive, &plan)?;
    Ok(Unpacked { folder, used })
}

type Archive = ZipArchive<BufReader<File>>;

/// The first pass. Writes nothing.
fn open_and_plan(
    file: &Path,
    limits: &Limits,
    used: &mut Used,
) -> Result<(Archive, Vec<Planned>), ArchiveError> {
    let archive = open(file, limits, used)?;
    let plan = plan(&archive, limits, used)?;
    Ok((archive, plan))
}

fn open(path: &Path, limits: &Limits, used: &mut Used) -> Result<Archive, ArchiveError> {
    // O_NONBLOCK keeps a FIFO from blocking the open. The player chose this file, so a link to it is followed.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path)
        .map_err(ArchiveError::Open)?;
    if !file.metadata().map_err(ArchiveError::Open)?.is_file() {
        return Err(ArchiveError::NotAFile);
    }
    let mut file = BufReader::new(file);
    let directory = directory::check(&mut file, limits, used)?;
    let config = Config {
        archive_offset: ArchiveOffset::Known(directory.archive_start),
    };
    let archive = ZipArchive::with_config(config, file).map_err(ArchiveError::Zip)?;
    if archive.central_directory_start() != directory.start {
        return Err(directory::invalid("the zip reader found another directory"));
    }
    used.entries += archive.len() as u64;
    if used.entries > limits.max_entries {
        return Err(ArchiveError::TooManyEntries {
            limit: limits.max_entries,
        });
    }
    // The reader keeps one entry per name, so the entries it lists would not show the repeat.
    if archive.has_duplicate_names() {
        return Err(ArchiveError::DuplicateNames);
    }
    Ok(archive)
}

/// One file or folder to make.
struct Planned {
    entry: usize,
    /// Relative to the temp folder, `/`-separated, every component checked.
    path: String,
    is_dir: bool,
}

/// Checks every entry and lists what to make. Writes nothing.
fn plan(archive: &Archive, limits: &Limits, used: &Used) -> Result<Vec<Planned>, ArchiveError> {
    let mut planned = Vec::new();
    let mut taken = Taken::default();
    for index in 0..archive.len() {
        let refuse = |problem| ArchiveError::Entry {
            entry: index,
            problem,
        };
        let entry = archive
            .by_index_data(index)
            .map_err(|error| refuse(EntryProblem::Read(error)))?;
        let name =
            name::check(entry.name_raw()).map_err(|problem| refuse(EntryProblem::Name(problem)))?;
        // `unix_mode` is empty or made up for an entry that says it was made on another system, so the mode bits are
        // also read as they are.
        if (entry.external_attributes() >> 16) & S_IFMT == S_IFLNK {
            return Err(refuse(EntryProblem::Symlink));
        }
        let kind = entry.unix_mode().map_or(0, |mode| mode & S_IFMT);
        if !matches!(kind, 0 | S_IFREG | S_IFDIR) {
            return Err(refuse(EntryProblem::SpecialFile));
        }
        if entry.encrypted() {
            return Err(refuse(EntryProblem::Encrypted));
        }
        if !matches!(
            entry.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(refuse(EntryProblem::Compression));
        }
        let is_dir = name.is_dir || kind == S_IFDIR;
        if is_dir && entry.size() > 0 {
            return Err(refuse(EntryProblem::DirectoryWithData));
        }
        if skipped(&name.components, is_dir) {
            continue;
        }
        let path = name.components.join("/");
        if !taken.claim(&path, is_dir) {
            return Err(ArchiveError::Collision { entry: index });
        }
        if used.folders + taken.folders.len() as u64 > limits.max_entries {
            return Err(ArchiveError::TooManyFolders {
                limit: limits.max_entries,
            });
        }
        planned.push(Planned {
            entry: index,
            path,
            is_dir,
        });
    }
    Ok(planned)
}

/// Whether an entry is macOS metadata rather than content.
fn skipped(components: &[&str], is_dir: bool) -> bool {
    match components {
        [MACOS_METADATA_FOLDER] => is_dir,
        [MACOS_METADATA_FOLDER, ..] => true,
        [.., last] => !is_dir && *last == FINDER_FILE,
        [] => false,
    }
}

/// The paths the entries so far take, lowercased, so that two entries that would be one file on APFS's default
/// case-insensitive volume are refused before anything is written. Names that only the file system folds together
/// (Unicode normalization, rarer case pairs) are caught by [`Output::write`].
#[derive(Default)]
struct Taken {
    files: HashSet<String>,
    /// For each folder in the set, the folders above it are too.
    folders: HashSet<String>,
}

impl Taken {
    /// Takes `path` and the folders above it. False when a file would share its path with a file or folder.
    fn claim(&mut self, path: &str, is_dir: bool) -> bool {
        let key = path.to_lowercase();
        if !is_dir && (self.folders.contains(&key) || !self.files.insert(key.clone())) {
            return false;
        }
        let mut folder = if is_dir { Some(&key[..]) } else { parent(&key) };
        while let Some(path) = folder {
            if self.files.contains(path) {
                return false;
            }
            // Its parents are in the set as well, so the walk costs no more than the folders it adds.
            if !self.folders.insert(path.to_owned()) {
                break;
            }
            folder = parent(path);
        }
        true
    }
}

/// The folder part of a `/`-separated relative path.
fn parent(path: &str) -> Option<&str> {
    path.rsplit_once('/').map(|(folder, _)| folder)
}

/// The second pass: makes planned files and folders under `root` and counts them.
struct Output<'a> {
    root: &'a Path,
    limits: &'a Limits,
    used: &'a mut Used,
}

impl Output<'_> {
    fn write_all(&mut self, archive: &mut Archive, plan: &[Planned]) -> Result<(), ArchiveError> {
        plan.iter()
            .try_for_each(|planned| self.write(archive, planned))
    }

    fn write(&mut self, archive: &mut Archive, planned: &Planned) -> Result<(), ArchiveError> {
        if planned.is_dir {
            return self.make_folder(&planned.path, planned.entry);
        }
        if let Some(folder) = parent(&planned.path) {
            self.make_folder(folder, planned.entry)?;
        }
        self.write_file(archive, planned)
    }

    /// Makes the folder `path` and those missing above it.
    fn make_folder(&mut self, path: &str, entry: usize) -> Result<(), ArchiveError> {
        let full = self.root.join(path);
        let mut made = fs::create_dir(&full);
        if let Err(error) = &made
            && error.kind() == io::ErrorKind::NotFound
            && let Some(above) = parent(path)
        {
            self.make_folder(above, entry)?;
            made = fs::create_dir(&full);
        }
        match made {
            Ok(()) => {
                self.used.folders += 1;
                // The first pass counts folders that differ only in case as one; a case-sensitive volume does not.
                if self.used.folders > self.limits.max_entries {
                    return Err(ArchiveError::TooManyFolders {
                        limit: self.limits.max_entries,
                    });
                }
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let meta = fs::symlink_metadata(&full).map_err(ArchiveError::Write)?;
                if meta.is_dir() {
                    Ok(())
                } else {
                    Err(ArchiveError::Collision { entry })
                }
            }
            // Something above it is a file.
            Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
                Err(ArchiveError::Collision { entry })
            }
            Err(error) => Err(ArchiveError::Write(error)),
        }
    }

    fn write_file(&mut self, archive: &mut Archive, planned: &Planned) -> Result<(), ArchiveError> {
        let index = planned.entry;
        let refuse = |problem| ArchiveError::Entry {
            entry: index,
            problem,
        };
        let options = ZipReadOptions::new().enforce_header_consistency(true);
        let entry = archive
            .by_index_with_options(index, options)
            .map_err(|error| refuse(EntryProblem::Read(error)))?;
        let declared = entry.size();
        // `create_new` fails on any existing name, a link included, and on a name the file system folds into one
        // already written.
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.root.join(&planned.path))
            .map_err(|error| match error.kind() {
                io::ErrorKind::AlreadyExists => ArchiveError::Collision { entry: index },
                _ => ArchiveError::Write(error),
            })?;
        let left = self.limits.max_total_bytes - self.used.bytes;
        let written = copy_capped(entry, self.limits.max_file_bytes.min(left), &mut file).map_err(
            |error| match error {
                CopyError::Read(error) => refuse(EntryProblem::Read(ZipError::Io(error))),
                CopyError::Write(error) => ArchiveError::Write(error),
                CopyError::OverCap if left < self.limits.max_file_bytes => ArchiveError::TooLarge {
                    limit: self.limits.max_total_bytes,
                },
                CopyError::OverCap => ArchiveError::FileTooLarge {
                    entry: index,
                    limit: self.limits.max_file_bytes,
                },
            },
        )?;
        if written != declared {
            return Err(refuse(EntryProblem::SizeMismatch));
        }
        self.used.files += 1;
        self.used.bytes += written;
        Ok(())
    }
}

#[derive(Debug)]
enum CopyError {
    Read(io::Error),
    Write(io::Error),
    OverCap,
}

/// Copies `reader` to `writer` and returns the byte count. A reader that holds more than `cap` bytes is
/// [`CopyError::OverCap`], with no byte past the cap written.
fn copy_capped(mut reader: impl Read, cap: u64, writer: &mut impl Write) -> Result<u64, CopyError> {
    let mut buffer = vec![0; COPY_BUFFER];
    let mut written = 0u64;
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => return Ok(written),
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(CopyError::Read(error)),
        };
        if count as u64 > cap - written {
            return Err(CopyError::OverCap);
        }
        writer
            .write_all(&buffer[..count])
            .map_err(CopyError::Write)?;
        written += count as u64;
    }
}

/// Makes an empty temp folder in the profile's folder, which must exist, for an import to move things through.
pub(super) fn temp_folder(data_dir: &Path, profile_id: &str) -> io::Result<TempFolder> {
    TempFolder::create(&paths::profile_data_dir(data_dir, profile_id), TEMP_PREFIX)
}

/// Makes an empty `.delete-*` folder in the profile's folder, which must exist, for a deleted item to go to.
pub(super) fn delete_folder(data_dir: &Path, profile_id: &str) -> io::Result<TempFolder> {
    TempFolder::create(
        &paths::profile_data_dir(data_dir, profile_id),
        DELETE_PREFIX,
    )
}

/// Makes an empty `.duplicate-*` folder beside the profiles' folders, for a copy of one of them.
pub(super) fn copy_folder(data_dir: &Path) -> io::Result<TempFolder> {
    TempFolder::create(&data_dir.join(paths::PROFILE_DATA_DIR), COPY_PREFIX)
}

/// A `.import-*`, `.delete-*` or `.duplicate-*` folder, locked while this value lives and removed when it is dropped.
#[derive(Debug)]
pub(super) struct TempFolder {
    path: PathBuf,
    /// Fields drop after `Drop::drop` has run, so the lock outlasts the removal.
    _lock: File,
}

impl TempFolder {
    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    fn create(parent: &Path, prefix: &str) -> io::Result<Self> {
        loop {
            let path = parent.join(format!("{prefix}{:016x}", random()?));
            match fs::create_dir(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
            match lock_folder(&path) {
                Ok(Some(lock)) => return Ok(Self { path, _lock: lock }),
                // Another unpack took the new folder for a leftover before it was locked, and removes it.
                Ok(None) => {}
                Err(error) => {
                    let _ = fs::remove_dir(&path);
                    return Err(error);
                }
            }
        }
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        // The next unpack tries again.
        remove(&self.path);
    }
}

/// Removes the temp folders in `parent` that no running import, delete or copy holds. Best effort: one that cannot be
/// removed is left.
pub(super) fn remove_leftovers(parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if ![TEMP_PREFIX, DELETE_PREFIX, COPY_PREFIX]
            .iter()
            .any(|prefix| name.as_encoded_bytes().starts_with(prefix.as_bytes()))
        {
            continue;
        }
        let path = entry.path();
        if let Ok(Some(_lock)) = lock_folder(&path) {
            remove(&path);
        }
    }
}

/// Removes the temp folder `path`, following no link. Best effort. A `.duplicate-*` folder that has locked files, which
/// can only be copies, is unlocked for it.
fn remove(path: &Path) {
    let is_copy = path
        .file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(COPY_PREFIX.as_bytes()));
    if fs::remove_dir_all(path).is_err() && is_copy {
        // The standard library cannot change file flags. `-P` leaves a link and what it points to as they are.
        let _ = Command::new("/usr/bin/chflags")
            .args(["-RP", "nouchg,nouappnd"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = fs::remove_dir_all(path);
    }
}

/// The folder at `path`, open and exclusively locked, or `None` when another process or thread holds it or it is
/// gone. A link or a file at `path` is an error.
fn lock_folder(path: &Path) -> io::Result<Option<File>> {
    let gone_is_none = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => Ok(None),
        _ => Err(error),
    };
    let folder = match OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::DIRECTORY).bits() as i32)
        .open(path)
    {
        Ok(folder) => folder,
        Err(error) => return gone_is_none(error),
    };
    match folder.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(error)) => return Err(error),
    }
    // The folder can be removed by its last holder between the open and the lock.
    let held = folder.metadata()?;
    match fs::symlink_metadata(path) {
        Ok(meta) if (meta.dev(), meta.ino()) == (held.dev(), held.ino()) => Ok(Some(folder)),
        Ok(_) => Ok(None),
        Err(error) => gone_is_none(error),
    }
}

pub(super) fn random() -> io::Result<u64> {
    let mut bytes = [0; 8];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(u64::from_ne_bytes(bytes))
}

/// Why an archive was not unpacked. Holds no path and no text from the archive, except in [`ZipError`]s, which
/// `source()` gives and no message shows. Entries are numbered from 0 here and from 1 in messages.
#[derive(Debug)]
pub enum ArchiveError {
    /// The profile is unknown, or a folder on the way to its data is a symbolic link.
    Content(ContentError),
    Open(io::Error),
    /// The path names a folder, FIFO, socket or device.
    NotAFile,
    /// Not a zip, or a zip the reader cannot handle.
    Zip(ZipError),
    DuplicateNames,
    TooManyEntries {
        limit: u64,
    },
    TooManyFolders {
        limit: u64,
    },
    /// The list of entries takes more bytes than this.
    DirectoryTooLarge {
        limit: u64,
    },
    Entry {
        entry: usize,
        problem: EntryProblem,
    },
    /// Two entries would be one file.
    Collision {
        entry: usize,
    },
    FileTooLarge {
        entry: usize,
        limit: u64,
    },
    /// All files together pass [`Limits::max_total_bytes`].
    TooLarge {
        limit: u64,
    },
    /// A file system error while writing the temp folder.
    Write(io::Error),
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Content(error) => write!(f, "{error}"),
            Self::Open(error) => write!(f, "could not open the file: {error}"),
            Self::NotAFile => f.write_str("it is not a regular file"),
            Self::Zip(_) => f.write_str("the file is not a readable zip archive"),
            Self::DuplicateNames => f.write_str("the archive has two entries with the same name"),
            Self::TooManyEntries { limit } => {
                write!(f, "the archive has more than {limit} entries")
            }
            Self::TooManyFolders { limit } => {
                write!(f, "the archive has more than {limit} folders")
            }
            Self::DirectoryTooLarge { limit } => {
                write!(f, "the archive's list of entries is over {limit} bytes")
            }
            Self::Entry { entry, problem } => {
                write!(f, "entry {} of the archive: {problem}", entry + 1)
            }
            Self::Collision { entry } => write!(
                f,
                "entry {} of the archive would overwrite another entry's file",
                entry + 1
            ),
            Self::FileTooLarge { entry, limit } => write!(
                f,
                "entry {} of the archive holds more than the {limit} bytes allowed",
                entry + 1
            ),
            Self::TooLarge { limit } => {
                write!(f, "the archive holds more than {limit} bytes in all")
            }
            Self::Write(error) => write!(f, "could not write the unpacked files: {error}"),
        }
    }
}

impl std::error::Error for ArchiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Content(error) => Some(error),
            Self::Open(error) | Self::Write(error) => Some(error),
            Self::Zip(error)
            | Self::Entry {
                problem: EntryProblem::Read(error),
                ..
            } => Some(error),
            _ => None,
        }
    }
}

impl From<ContentError> for ArchiveError {
    fn from(error: ContentError) -> Self {
        Self::Content(error)
    }
}
