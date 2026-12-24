//! Imports a game version the player already has into `<data dir>/versions/<versionName>/`: from an extracted folder
//! (ADR-002, option A), or from its APK files, only with Minecraft's own signature and behind a Google Play licence check
//! (option B, [`import_apks`]).
//!
//! [`import_folder`] takes an extracted version, the layout of docs/upstream/client-cli.md, "The game folder". The
//! folder can hold anything, so the work is in two passes, as in [`extract`](crate::apk::extract). [`source`] reads the
//! manifest and looks at every file without writing; [`copy`] then writes into a temp folder in `versions`, which is
//! renamed into place once every file is there and the source is still what was looked at. A version folder is thus
//! whole or absent, also after a kill. The temp folder has the name of an extraction's, so [`VersionsLock`] cleans up
//! after a killed import too.
//!
//! The import takes the versions lock only while it moves an incomplete folder of the version out of the way, as a
//! download does. A download, an import and a delete of one version can therefore run side by side: the rename into
//! place replaces no folder that holds something, so the first to finish wins and the other is refused as already
//! installed. A launch sees the version only once it is in place.
//!
//! The source is only ever opened for reading. macOS itself may note a read in a file's or folder's access time.

mod apks;
mod copy;
mod genuine;
mod source;
#[cfg(test)]
mod tests;

use std::fmt;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::apk::MANIFEST_ENTRY;
use crate::apk::extract::{ExtractError, GAME_LIBRARY, GAME_PACKAGES, Limits, NameProblem};
use crate::apk::manifest::ManifestError;
use crate::install::{self, InstallError, VersionsLock};
use crate::installed;
use crate::paths;

#[cfg(test)]
use copy::FILE_MODE;
use copy::TempDir;
use source::Source;

pub use apks::{ApkImportError, import_apks};
pub use genuine::TRUSTED_SIGNER_ENV;

/// How long an import waits for a delete or a download to let go of the versions folder, seconds of work each.
const LOCK_WAIT: Duration = Duration::from_secs(30);

/// A point an import has reached, where a test can look at what a kill would leave, or get in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The source has been looked at, and nothing is written yet.
    Planned,
    /// One more file is in the temp folder.
    FileCopied,
    /// All files are, and the second look at the source is still to come.
    AllCopied,
    /// The copy is known to be whole, and is not yet in place.
    Checked,
    /// Nothing has the version's name, and the copy is about to take it.
    Placing,
}

/// Copies the extracted game version in `folder` into bmac's versions and returns its name, which comes from the
/// folder's `AndroidManifest.xml`.
///
/// Takes `AndroidManifest.xml`, `assets/` and `lib/arm64-v8a/`, and looks at nothing else. Refuses an installed
/// version, a symbolic link or special file among what it takes, and more than [`Limits::default`] allows. `folder` may
/// itself be a link to the version's folder. Does not ask whether the player owns the game (ADR-002, question 2).
pub fn import_folder(data_dir: &Path, folder: &Path) -> Result<String, ImportError> {
    import_with(data_dir, folder, &Limits::default(), LOCK_WAIT, &mut |_| {})
}

fn import_with(
    data_dir: &Path,
    folder: &Path,
    limits: &Limits,
    lock_wait: Duration,
    reached: &mut dyn FnMut(Step),
) -> Result<String, ImportError> {
    let root = fs::canonicalize(folder).map_err(ImportError::Open)?;
    if !fs::metadata(&root).map_err(ImportError::Open)?.is_dir() {
        return Err(NotAVersion::NotAFolder.into());
    }
    let versions = paths::versions_dir(data_dir);
    refuse_link(data_dir, "data")?;
    refuse_link(&versions, "versions")?;

    let (mut source, name) = Source::open(root)?;
    let target = versions.join(&name);
    install::is_replaceable(&target, &name)?;
    // Before anything is written or cleaned up in `versions`, so that neither can touch the source.
    refuse_overlap(source.root(), &versions)?;
    source.plan(limits)?;
    reached(Step::Planned);

    fs::create_dir_all(&versions).map_err(ImportError::Write)?;
    VersionsLock::remove_leftovers_if_free(&versions);
    let temp = TempDir::create(&versions, &name).map_err(ImportError::Write)?;
    let volume = fs::metadata(temp.path()).map_err(ImportError::Write)?.dev();
    let free = install::free_space(temp.path()).map_err(ImportError::Write)?;
    refuse_without_space(&source, volume, free)?;
    copy::copy(&source, temp.path(), reached)?;
    reached(Step::AllCopied);
    source.check_unchanged()?;
    reached(Step::Checked);

    put_in_place(&versions, &name, lock_wait, reached, |target| {
        temp.place(target)
    })?;
    Ok(name)
}

/// Frees the name `name` in `versions` and has `rename` give it to the whole version it has ready. Of two that do this
/// at the same time the first wins.
fn put_in_place(
    versions: &Path,
    name: &str,
    lock_wait: Duration,
    reached: &mut dyn FnMut(Step),
    rename: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), ImportError> {
    let start = Instant::now();
    let mut waited_long = || start.elapsed() >= lock_wait;
    install::make_room_with(versions, name, &mut waited_long, &|_| {})?;
    reached(Step::Placing);
    let target = versions.join(name);
    rename(&target).map_err(|error| {
        // Another import or a download may have finished the version since.
        if installed::is_complete(&target) {
            ImportError::AlreadyInstalled {
                version: name.to_owned(),
            }
        } else {
            ImportError::Write(error)
        }
    })
}

/// Refuses a folder that is a symbolic link, which every write below it would follow.
fn refuse_link(path: &Path, folder: &'static str) -> Result<(), ImportError> {
    if fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink()) {
        return Err(ImportError::LinkedFolder { folder });
    }
    Ok(())
}

/// Refuses a source in `versions`, where an import replaces and cleans up folders, and one that `versions` is in, which
/// an import would write to. Folders are told apart by their inode, as one folder can have several paths.
fn refuse_overlap(root: &Path, versions: &Path) -> Result<(), ImportError> {
    let place = versions
        .ancestors()
        .find_map(|folder| fs::canonicalize(folder).ok())
        .unwrap_or_else(|| versions.to_path_buf());
    if is_in(&place, root).map_err(ImportError::Open)?
        || (versions.exists() && is_in(root, versions).map_err(ImportError::Write)?)
    {
        return Err(ImportError::Overlaps);
    }
    Ok(())
}

/// Whether the canonical `path` is `folder` or below it.
fn is_in(path: &Path, folder: &Path) -> io::Result<bool> {
    let id = |path: &Path| fs::metadata(path).map(|meta| (meta.dev(), meta.ino()));
    let folder = id(folder)?;
    Ok(path
        .ancestors()
        .any(|above| id(above).is_ok_and(|above| above == folder)))
}

/// Refuses a copy that the volume `volume`, with `free` bytes left, has no room for. Files on that volume are cloned,
/// which takes next to none; where the volume cannot clone, a full disk shows while the files are written.
fn refuse_without_space(source: &Source, volume: u64, free: u64) -> Result<(), ImportError> {
    if source.bytes_off(volume) > free {
        return Err(ImportError::Write(io::ErrorKind::StorageFull.into()));
    }
    Ok(())
}

/// Why a version was not imported. Nothing of the import is left in the versions folder. Holds no path but `item`, which
/// is relative to the imported folder.
#[derive(Debug)]
pub enum ImportError {
    /// The folder is not there, or the system will not let bmac look at it.
    Open(io::Error),
    NotAVersion(NotAVersion),
    /// A file or folder that is not copied, and so the version is not.
    Item {
        item: String,
        problem: ItemProblem,
    },
    TooManyFiles {
        limit: u64,
    },
    TooLarge {
        limit: u64,
    },
    AlreadyInstalled {
        version: String,
    },
    /// The folder is in bmac's versions folder, or the other way round.
    Overlaps,
    /// A folder bmac writes to is a symbolic link: `folder` is `data`, `versions` or `version`.
    LinkedFolder {
        folder: &'static str,
    },
    Read {
        item: String,
        error: io::Error,
    },
    /// A file or folder changed or went while the version was imported.
    Changed,
    /// A download or a delete kept the versions folder in use for too long.
    InUse,
    Write(io::Error),
}

/// What makes a folder no game version bmac can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotAVersion {
    NotAFolder,
    NoManifest,
    Manifest(ManifestError),
    /// The package is not one of [`GAME_PACKAGES`]. It passed the manifest reader's character check.
    NotAGame {
        package: String,
    },
    /// The manifest is that of a split APK, which some extractors leave in place of the game's own.
    SplitManifest,
    NoVersionName,
    /// The version name is not a plain folder name.
    BadVersionName,
    NoAssets,
    NoGameLibrary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemProblem {
    Symlink,
    /// Neither a file nor a folder, or a file where the game has a folder, or the reverse.
    WrongType,
    Name(NameProblem),
    /// The volume of the versions folder takes its name for that of another file.
    Collision,
}

impl From<NotAVersion> for ImportError {
    fn from(why: NotAVersion) -> Self {
        Self::NotAVersion(why)
    }
}

/// For what [`install::is_replaceable`] and [`install::make_room_with`] fail with.
impl From<InstallError> for ImportError {
    fn from(error: InstallError) -> Self {
        match error {
            InstallError::AlreadyInstalled { version } => Self::AlreadyInstalled { version },
            InstallError::LinkedFolder { folder } => Self::LinkedFolder { folder },
            InstallError::Download { .. } => Self::InUse,
            InstallError::Extract(ExtractError::Write(error)) => Self::Write(error),
            other => Self::Write(io::Error::other(other.to_string())),
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(error) => write!(f, "could not open the folder: {error}"),
            Self::NotAVersion(why) => write!(f, "not a game version bmac can import: {why}"),
            Self::Item { item, problem } => write!(f, "{item:?} {problem}"),
            Self::TooManyFiles { limit } => {
                write!(f, "the folder has more than {limit} files and folders")
            }
            Self::TooLarge { limit } => {
                write!(f, "the game files would take more than {limit} bytes")
            }
            Self::AlreadyInstalled { version } => {
                write!(f, "game version {version} is already installed")
            }
            Self::Overlaps => f.write_str(
                "the folder is in bmac's versions folder or holds it; choose a version folder outside bmac's own",
            ),
            Self::LinkedFolder { folder } => write!(
                f,
                "the {folder} folder is a symbolic link; bmac writes game versions only to a real folder"
            ),
            Self::Read { item, error } => write!(f, "could not read {item:?}: {error}"),
            Self::Changed => f.write_str(
                "the folder changed while it was being imported; try again once nothing else uses it",
            ),
            Self::InUse => f.write_str(
                "a download or a version delete has kept the versions folder in use for too long; try again once it \
                 has finished",
            ),
            Self::Write(error) => write!(f, "could not write the game version folder: {error}"),
        }
    }
}

impl fmt::Display for NotAVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAFolder => f.write_str("it is not a folder"),
            Self::NoManifest => write!(f, "it has no {MANIFEST_ENTRY}"),
            Self::Manifest(error) => write!(f, "{MANIFEST_ENTRY}: {error}"),
            Self::NotAGame { package } => write!(
                f,
                "its package {package} is not Minecraft ({})",
                GAME_PACKAGES.join(", ")
            ),
            Self::SplitManifest => write!(
                f,
                "its {MANIFEST_ENTRY} is that of a split APK, not the game's own"
            ),
            Self::NoVersionName => write!(f, "its {MANIFEST_ENTRY} has no versionName"),
            Self::BadVersionName => f.write_str("its version name is not a plain name"),
            Self::NoAssets => f.write_str("it has no assets folder"),
            Self::NoGameLibrary => write!(f, "it has no {GAME_LIBRARY}"),
        }
    }
}

impl fmt::Display for ItemProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Symlink => {
                f.write_str("is a symbolic link; bmac imports only real files and folders")
            }
            Self::WrongType => f.write_str("is not the file or folder it should be"),
            Self::Name(problem) => write!(f, "cannot be copied: its name {problem}"),
            Self::Collision => {
                f.write_str("has a name that the versions folder's disk takes for another file's")
            }
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Open(error) | Self::Read { error, .. } | Self::Write(error) => Some(error),
            Self::NotAVersion(NotAVersion::Manifest(error)) => Some(error),
            _ => None,
        }
    }
}
