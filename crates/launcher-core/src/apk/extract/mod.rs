//! Turns a base APK and its split APKs into one game version folder, `<data dir>/versions/<versionName>/`, in the
//! layout `mcpelauncher-client -dg` reads (docs/upstream/client-cli.md, "The game folder").
//!
//! APKs are untrusted input, so the work is in two passes. The first opens every APK and checks everything that
//! can be checked without writing: the manifests, every entry's name and type, sizes against [`Limits`], and that
//! no two entries land on one file. Only then does the second pass write, into a temp folder next to the target,
//! which is renamed into place once every file is complete. On any error the temp folder is removed, so a
//! `versions/<versionName>` folder is either whole or absent. Errors name APKs and entries by position and hold
//! no text from the archive.
//!
//! A data or `versions` folder that is a symbolic link is refused. Inside the temp folder, a folder's type is
//! checked and then used, so a process of the same user could swap in a link between the two; such a process
//! can write the user's files anyway. Files are not flushed to disk before the rename, as upstream does not.

pub(crate) mod name;

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use zip::result::ZipError;
use zip::{CompressionMethod, ZipArchive, ZipReadOptions};

use super::manifest::{self, ApkError, ApkInfo};
use crate::paths;

pub use name::NameProblem;

/// The packages upstream accepts as the game ([ui] `apkextractiontask.cpp:55-90`).
pub const GAME_PACKAGES: [&str; 3] = [
    "com.mojang.minecraftpe",
    "com.mojang.minecrafttrialpe",
    "com.mojang.minecraftedu",
];

/// The game library for the only ABI bmac runs, arm64 macOS.
pub const GAME_LIBRARY: &str = "lib/arm64-v8a/libminecraftpe.so";

/// Temp folders sit next to the version folders. The leading dot keeps them out of a listing of versions.
const TEMP_PREFIX: &str = ".extract-";

pub(crate) const S_IFMT: u32 = 0o170_000;
pub(crate) const S_IFREG: u32 = 0o100_000;
pub(crate) const S_IFDIR: u32 = 0o040_000;
pub(crate) const S_IFLNK: u32 = 0o120_000;

/// Bounds on what one extraction may write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Entries across all APKs, counted from the zip directories before any entry is read.
    pub max_entries: u64,
    /// Bytes in one written file.
    pub max_entry_bytes: u64,
    /// Bytes in all written files. A caller that knows the free disk space can lower this to it.
    pub max_total_bytes: u64,
}

impl Default for Limits {
    /// A game version is about 1.5 GB in some tens of thousands of files, its largest file a library of about
    /// 200 MB. The defaults leave several times that room and still stop a hostile archive well short of
    /// filling a disk.
    fn default() -> Self {
        Self {
            max_entries: 200_000,
            max_entry_bytes: 1 << 30,
            max_total_bytes: 8 << 30,
        }
    }
}

/// A finished extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    /// `<data dir>/versions/<versionName>`, the folder to pass as `-dg`.
    pub path: PathBuf,
    /// The base APK's manifest.
    pub info: ApkInfo,
    /// Files written, the manifest included.
    pub files: u64,
    /// Bytes written, the manifest included.
    pub bytes: u64,
}

/// Extracts `apks`, one base APK and any number of its splits in any order, into
/// `<data_dir>/versions/<versionName>/`. Refuses if that folder exists.
pub fn extract_version<P: AsRef<Path>>(
    apks: &[P],
    data_dir: &Path,
    limits: &Limits,
) -> Result<Extracted, ExtractError> {
    let open = |(apk, path): (usize, &P)| {
        let file = File::open(path).map_err(|error| ExtractError::Open { apk, error })?;
        Ok(BufReader::new(file))
    };
    extract_opened(apks.iter().enumerate().map(open), data_dir, limits)
}

/// [`extract_version`] of APKs that are open already.
pub(crate) fn extract_opened<R: Read + Seek>(
    apks: impl IntoIterator<Item = Result<R, ExtractError>>,
    data_dir: &Path,
    limits: &Limits,
) -> Result<Extracted, ExtractError> {
    let mut opened = read_all(apks, limits)?;
    if opened.is_empty() {
        return Err(ExtractError::NoApks);
    }
    let base = check_set(&opened)?;
    let info = opened[base].info.clone();
    let version = info
        .version_name()
        .ok_or(ExtractError::NoVersionName)?
        .to_owned();
    let versions = paths::versions_dir(data_dir);
    let target = versions.join(&version);
    if exists(&target) {
        return Err(ExtractError::VersionExists { version });
    }
    let plan = plan(&opened, limits)?;

    refuse_link(data_dir, "data")?;
    refuse_link(&versions, "versions")?;
    fs::create_dir_all(&versions).map_err(ExtractError::Write)?;
    let temp = TempDir::create(&versions, &version)?;
    let manifest = &opened[base].manifest;
    write_new(&temp.path.join(super::MANIFEST_ENTRY))
        .and_then(|mut file| file.write_all(manifest))
        .map_err(ExtractError::Write)?;
    let mut bytes = manifest.len() as u64;
    for planned in &plan {
        write_entry(&mut opened[planned.apk].archive, planned, &temp.path)?;
        bytes += planned.size;
    }

    // `exists` ran before the work; this catches a folder that appeared since. rename(2) would replace an
    // empty directory, so check again right before it. A non-empty folder makes rename fail on its own.
    if exists(&target) {
        return Err(ExtractError::VersionExists { version });
    }
    fs::rename(&temp.path, &target).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists | io::ErrorKind::DirectoryNotEmpty => {
            ExtractError::VersionExists {
                version: version.clone(),
            }
        }
        _ => ExtractError::Write(error),
    })?;
    temp.keep();
    Ok(Extracted {
        path: target,
        info,
        files: plan.len() as u64 + 1,
        bytes,
    })
}

struct OpenApk<R> {
    archive: ZipArchive<R>,
    manifest: Vec<u8>,
    info: ApkInfo,
}

fn read_all<R: Read + Seek>(
    apks: impl IntoIterator<Item = Result<R, ExtractError>>,
    limits: &Limits,
) -> Result<Vec<OpenApk<R>>, ExtractError> {
    let mut opened = Vec::new();
    let mut entries = 0u64;
    for (apk, reader) in apks.into_iter().enumerate() {
        let mut archive =
            ZipArchive::new(reader?).map_err(|error| ExtractError::Zip { apk, error })?;
        entries = entries.saturating_add(archive.len() as u64);
        if entries > limits.max_entries {
            return Err(ExtractError::TooManyEntries {
                limit: limits.max_entries,
            });
        }
        // A zip with two entries of one name means different things to different readers.
        if archive.has_duplicate_names() {
            return Err(ExtractError::DuplicateNames { apk });
        }
        let (manifest, info) = manifest::read_manifest(&mut archive)
            .map_err(|error| ExtractError::Manifest { apk, error })?;
        opened.push(OpenApk {
            archive,
            manifest,
            info,
        });
    }
    Ok(opened)
}

/// Checks that the APKs form one game version, and returns the base APK's position.
fn check_set<R>(apks: &[OpenApk<R>]) -> Result<usize, ExtractError> {
    let mut base = None;
    for (index, apk) in apks.iter().enumerate() {
        if apk.info.split().is_none() {
            if base.is_some() {
                return Err(ExtractError::SeveralBases);
            }
            base = Some(index);
        }
    }
    let base = base.ok_or(ExtractError::NoBase)?;
    let package = apks[base].info.package();
    let version_code = apks[base].info.version_code();
    if !GAME_PACKAGES.contains(&package) {
        return Err(ExtractError::NotAGame {
            package: package.to_owned(),
        });
    }
    let mut splits = HashSet::new();
    for (index, apk) in apks.iter().enumerate() {
        if apk.info.package() != package {
            return Err(ExtractError::MixedPackage { apk: index });
        }
        if apk.info.version_code() != version_code {
            return Err(ExtractError::MixedVersionCode { apk: index });
        }
        if let Some(split) = apk.info.split()
            && !splits.insert(split)
        {
            return Err(ExtractError::RepeatedSplit { apk: index });
        }
    }
    Ok(base)
}

/// One file to write.
struct Planned {
    apk: usize,
    entry: usize,
    /// Relative path in the game folder, `/`-separated, every component checked.
    destination: String,
    size: u64,
}

/// Checks every entry of every APK and lists the files to write. Writes nothing.
fn plan<R: Read + Seek>(
    apks: &[OpenApk<R>],
    limits: &Limits,
) -> Result<Vec<Planned>, ExtractError> {
    let mut planned = Vec::new();
    let mut total = 0u64;
    // Case-folded paths of files and of the folders above them, so that two entries that would be one file on
    // APFS's default case-insensitive volume are refused before anything is written. Names that differ only in
    // Unicode normalization are caught when the file is created, by the file system itself.
    let mut files = HashSet::new();
    let mut folders = HashSet::new();
    let mut has_library = false;
    for (apk_index, apk) in apks.iter().enumerate() {
        for entry_index in 0..apk.archive.len() {
            let refuse = |problem| ExtractError::Entry {
                apk: apk_index,
                entry: entry_index,
                problem,
            };
            let entry =
                apk.archive
                    .by_index_data(entry_index)
                    .map_err(|error| ExtractError::Zip {
                        apk: apk_index,
                        error,
                    })?;
            let name = name::check(entry.name_raw())
                .map_err(|problem| refuse(EntryProblem::Name(problem)))?;
            match entry.unix_mode().map(|mode| mode & S_IFMT) {
                None | Some(0 | S_IFREG | S_IFDIR) => {}
                Some(S_IFLNK) => return Err(refuse(EntryProblem::Symlink)),
                Some(_) => return Err(refuse(EntryProblem::SpecialFile)),
            }
            let is_dir = name.is_dir
                || entry
                    .unix_mode()
                    .is_some_and(|mode| mode & S_IFMT == S_IFDIR);
            if is_dir {
                if entry.size() > 0 {
                    return Err(refuse(EntryProblem::DirectoryWithData));
                }
                continue;
            }
            let Some(destination) = name::destination(&name.components) else {
                continue;
            };
            if entry.encrypted() {
                return Err(refuse(EntryProblem::Encrypted));
            }
            if !matches!(
                entry.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            ) {
                return Err(refuse(EntryProblem::Compression));
            }
            let size = entry.size();
            if size > limits.max_entry_bytes {
                return Err(refuse(EntryProblem::TooLarge {
                    size,
                    limit: limits.max_entry_bytes,
                }));
            }
            total = total.saturating_add(size);
            if total > limits.max_total_bytes {
                return Err(ExtractError::TooLarge {
                    limit: limits.max_total_bytes,
                });
            }

            let destination = destination.join("/");
            let key = destination.to_lowercase();
            let collides = files.contains(&key)
                || folders.contains(&key)
                || ancestors(&key).any(|folder| files.contains(folder));
            if collides {
                return Err(ExtractError::Collision {
                    apk: apk_index,
                    entry: entry_index,
                });
            }
            folders.extend(ancestors(&key).map(str::to_owned));
            files.insert(key);
            if destination == GAME_LIBRARY && size > 0 {
                has_library = true;
            }
            planned.push(Planned {
                apk: apk_index,
                entry: entry_index,
                destination,
                size,
            });
        }
    }
    if !has_library {
        return Err(ExtractError::NoGameLibrary);
    }
    Ok(planned)
}

/// The folders above a `/`-separated relative path: `a/b/c` gives `a` and `a/b`.
fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(move |(at, _)| &path[..at])
}

/// Writes one planned entry under `root`. The entry must inflate to exactly the size its header declares;
/// reading stops one byte past it, so a deflate bomb costs at most that.
fn write_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    planned: &Planned,
    root: &Path,
) -> Result<(), ExtractError> {
    let refuse = |problem| ExtractError::Entry {
        apk: planned.apk,
        entry: planned.entry,
        problem,
    };
    let collision = || ExtractError::Collision {
        apk: planned.apk,
        entry: planned.entry,
    };
    let mut components: Vec<&str> = planned.destination.split('/').collect();
    let file_name = components.pop().unwrap_or_default();
    let mut path = root.to_path_buf();
    for folder in components {
        path.push(folder);
        match fs::create_dir(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                // Only bmac writes inside the temp folder and it never makes links, but check the type rather
                // than trust that: a file here means two entries claim one name.
                let kind = fs::symlink_metadata(&path)
                    .map_err(ExtractError::Write)?
                    .file_type();
                if !kind.is_dir() {
                    return Err(collision());
                }
            }
            Err(error) => return Err(ExtractError::Write(error)),
        }
    }
    path.push(file_name);

    let options = ZipReadOptions::new().enforce_header_consistency(true);
    let entry = archive
        .by_index_with_options(planned.entry, options)
        .map_err(|error| refuse(EntryProblem::Read(error)))?;
    // `create_new` fails on any existing name, a link included, and on a name the file system folds into one
    // already written (case, Unicode normalization).
    let file = write_new(&path).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => collision(),
        _ => ExtractError::Write(error),
    })?;
    let mut writer = BufWriter::new(file);
    let written = copy_bounded(entry, planned.size, &mut writer).map_err(|error| {
        if error.kind() == io::ErrorKind::StorageFull {
            ExtractError::Write(error)
        } else {
            refuse(EntryProblem::Read(ZipError::Io(error)))
        }
    })?;
    if written != planned.size {
        return Err(refuse(EntryProblem::SizeMismatch));
    }
    writer.flush().map_err(ExtractError::Write)?;
    Ok(())
}

/// Copies `reader` to `writer` and returns the byte count, reading at most `size + 1` bytes: one past the size
/// is enough to tell that an entry holds more than it declares. The zip reader has its own check against the
/// declared size; this one does not depend on it.
fn copy_bounded(reader: impl Read, size: u64, writer: &mut impl Write) -> io::Result<u64> {
    io::copy(&mut reader.take(size.saturating_add(1)), writer)
}

fn write_new(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Refuses a folder that is a symbolic link, which `create_dir_all` and the writes below it would follow.
fn refuse_link(path: &Path, folder: &'static str) -> Result<(), ExtractError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(ExtractError::LinkedFolder { folder })
        }
        _ => Ok(()),
    }
}

/// Whether anything, a dangling link included, has this name.
fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// A temp folder that is removed when dropped, unless kept.
struct TempDir {
    path: PathBuf,
    keep: bool,
}

impl TempDir {
    fn create(parent: &Path, version: &str) -> Result<Self, ExtractError> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        loop {
            let count = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("{TEMP_PREFIX}{version}-{pid}-{count}"));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, keep: false }),
                // A folder left by an earlier process with the same pid; try the next name.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(ExtractError::Write(error)),
            }
        }
    }

    fn keep(mut self) {
        self.keep = true;
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.keep {
            // Best effort: the error being returned matters more than a failed cleanup. `remove_dir_all` does not
            // follow links.
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Why an extraction was refused. APKs and entries are numbered from 0 here and from 1 in messages.
#[derive(Debug)]
pub enum ExtractError {
    NoApks,
    Open {
        apk: usize,
        error: io::Error,
    },
    /// Not a zip, or a zip the reader cannot handle.
    Zip {
        apk: usize,
        error: ZipError,
    },
    Manifest {
        apk: usize,
        error: ApkError,
    },
    DuplicateNames {
        apk: usize,
    },
    NoBase,
    SeveralBases,
    RepeatedSplit {
        apk: usize,
    },
    /// The base APK's package is not one of [`GAME_PACKAGES`]. The package passed T-006's character check.
    NotAGame {
        package: String,
    },
    MixedPackage {
        apk: usize,
    },
    MixedVersionCode {
        apk: usize,
    },
    NoVersionName,
    Entry {
        apk: usize,
        entry: usize,
        problem: EntryProblem,
    },
    /// Two entries would be one file in the game folder.
    Collision {
        apk: usize,
        entry: usize,
    },
    TooManyEntries {
        limit: u64,
    },
    TooLarge {
        limit: u64,
    },
    NoGameLibrary,
    VersionExists {
        version: String,
    },
    /// The data folder or its `versions` folder is a symbolic link, which would send the files elsewhere.
    LinkedFolder {
        folder: &'static str,
    },
    /// A file system error while writing the version folder.
    Write(io::Error),
}

#[derive(Debug)]
pub enum EntryProblem {
    Name(NameProblem),
    Symlink,
    /// A device, FIFO, socket or other non-regular file.
    SpecialFile,
    DirectoryWithData,
    Encrypted,
    /// Neither stored nor deflated.
    Compression,
    TooLarge {
        size: u64,
        limit: u64,
    },
    /// The entry inflates to more or fewer bytes than its header declares.
    SizeMismatch,
    Read(ZipError),
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoApks => f.write_str("no APK was given"),
            Self::Open { apk, error } => write!(f, "could not open APK {}: {error}", apk + 1),
            Self::Zip { apk, error } => {
                write!(f, "APK {} is not a readable zip file: {error}", apk + 1)
            }
            Self::Manifest { apk, error } => write!(f, "APK {}: {error}", apk + 1),
            Self::DuplicateNames { apk } => {
                write!(f, "APK {} has two entries with the same name", apk + 1)
            }
            Self::NoBase => f.write_str("none of the APKs is a base APK"),
            Self::SeveralBases => f.write_str("more than one of the APKs is a base APK"),
            Self::RepeatedSplit { apk } => {
                write!(f, "APK {} repeats a split that an earlier APK has", apk + 1)
            }
            Self::NotAGame { package } => write!(
                f,
                "the base APK's package {package} is not Minecraft ({})",
                GAME_PACKAGES.join(", ")
            ),
            Self::MixedPackage { apk } => {
                write!(
                    f,
                    "APK {} has a different package from the base APK",
                    apk + 1
                )
            }
            Self::MixedVersionCode { apk } => write!(
                f,
                "APK {} has a different versionCode from the base APK",
                apk + 1
            ),
            Self::NoVersionName => f.write_str("the base APK has no versionName"),
            Self::Entry {
                apk,
                entry,
                problem,
            } => write!(f, "entry {} of APK {}: {problem}", entry + 1, apk + 1),
            Self::Collision { apk, entry } => write!(
                f,
                "entry {} of APK {} would overwrite another entry's file",
                entry + 1,
                apk + 1
            ),
            Self::TooManyEntries { limit } => {
                write!(f, "the APKs have more than {limit} entries in all")
            }
            Self::TooLarge { limit } => {
                write!(f, "the game files would take more than {limit} bytes")
            }
            Self::NoGameLibrary => write!(f, "the APKs have no {GAME_LIBRARY}"),
            Self::LinkedFolder { folder } => write!(
                f,
                "the {folder} folder is a symbolic link; bmac writes game versions only to a real folder"
            ),
            Self::VersionExists { version } => {
                write!(f, "game version {version} is already installed")
            }
            Self::Write(error) => write!(f, "could not write the game version folder: {error}"),
        }
    }
}

impl fmt::Display for EntryProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(problem) => write!(f, "the name {problem}"),
            Self::Symlink => f.write_str("is a symbolic link"),
            Self::SpecialFile => f.write_str("is not a regular file"),
            Self::DirectoryWithData => f.write_str("is a directory that holds data"),
            Self::Encrypted => f.write_str("is encrypted"),
            Self::Compression => f.write_str("uses a compression method other than deflate"),
            Self::TooLarge { size, limit } => {
                write!(f, "is {size} bytes, more than the {limit} bytes allowed")
            }
            Self::SizeMismatch => {
                f.write_str("does not hold the number of bytes its header declares")
            }
            // Some of the zip reader's messages quote entry names, so the reader's error stays out of the
            // message; `source()` still gives it to a caller that wants it.
            Self::Read(_) => {
                f.write_str("could not be read: its zip data is damaged or inconsistent")
            }
        }
    }
}

impl std::error::Error for ExtractError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Open { error, .. } | Self::Write(error) => Some(error),
            Self::Zip { error, .. } => Some(error),
            Self::Manifest { error, .. } => Some(error),
            Self::Entry {
                problem: EntryProblem::Read(error),
                ..
            } => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
