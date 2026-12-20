//! Fetches the launch files bmac can download from a fixed release asset (ADR-015 decision 5, ADR-016).
//!
//! [`builtin`] is the compiled sources table: per asset its URL, size and sha256, and either the zip entries it
//! yields or, for a plain file, the one file it is, each mapped to a file under [`LAUNCH_FILES_DIR`] that a launch
//! recipe checks by hash. The recipe stays the one place an expected file hash lives
//! ([`launch::hashed_launch_files`]); the table holds only the assets' own hashes.
//!
//! [`fetch`] skips an archive whose files are all in place and matching, without a request. Otherwise it downloads
//! the archive to `<data dir>/downloads/.launch-files/<name>` through [`download::download`], so an interrupted
//! fetch resumes from its `.part`, checks the archive's size and sha256, extracts each needed entry to a temp
//! sibling of its target, checks it against the recipe and renames it into place, then deletes the archive. A plain
//! file is copied to a temp sibling of its target the same way, as if it were the archive's one entry. The leading
//! dot keeps the folder clear of version names, which start with a letter or digit.
//!
//! An archive with a [`Archive::folder`] yields a whole folder, the graphics set from upstream's `mvk-angle.zip`:
//! all its entries are written into a temp sibling of the folder, and only once every one checks is the temp folder
//! swapped with the old one in one rename. A launch never finds the set half written, and a failure leaves the
//! previous folder as it was.
//!
//! Requests go only to [`BUILTIN_HOSTS`], over https. Debug builds only: `$BMAC_LAUNCH_SOURCES` names a JSON file
//! in the table's shape that replaces it; its URLs' hosts become the allowed hosts, and their origins may be plain
//! http, for a mock server.
//!
//! [`fetch_substitutes`] places the libraries a recipe takes from another game version, read out of Google Play's
//! delivery of that version with the player's account ([`substitutes`]).
//!
//! [`LaunchFiles`] holds both kinds for one game version, for [`install::make_ready`] to fetch with the version.
//!
//! Errors hold no URL: release asset redirects carry signed query strings, and Google Play's URLs and cookie are
//! secrets.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use rustix::fs::{CWD, RenameFlags, renameat_with};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use ureq::http::Uri;
use zip::result::ZipError;
use zip::{ZipArchive, ZipReadOptions};

use crate::apk::remote::RemoteZipError;
use crate::download::{self, Digest, Download, DownloadError};
use crate::google::play::delivery::DeliveryError;
use crate::http::{self, Http, HttpError};
use crate::install::{self, DOWNLOADS_DIR, PROGRESS_INTERVAL};
use crate::launch::{self, HashedFile, LAUNCH_FILES_DIR, LaunchError, REQUIRED_LAUNCH_FILES, Role};

mod for_version;
mod substitutes;

pub use for_version::LaunchFiles;
pub(crate) use for_version::Missing;
pub use substitutes::{NATIVE_SPLIT, fetch_substitutes};

/// Debug builds only: the absolute path of a JSON file in the sources table's shape, which replaces [`builtin`].
pub const SOURCES_ENV: &str = "BMAC_LAUNCH_SOURCES";

/// Under [`DOWNLOADS_DIR`]: where archives are downloaded, and deleted once extracted.
pub const ARCHIVES_DIR: &str = ".launch-files";

/// The hosts [`builtin`]'s downloads may reach. ADR-016 saw `github.com` answer each release URL with one redirect
/// to `release-assets.githubusercontent.com`. GitHub has served release assets from
/// `objects.githubusercontent.com` before, and it is allowed per ADR-016.
pub const BUILTIN_HOSTS: [&str; 3] = [
    "github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];

/// ADR-016 saw one PlayFab transfer stall for two minutes and then finish. A stalled read ends after the HTTP
/// client's read timeout, and each further attempt resumes from the `.part`.
const ATTEMPTS: usize = 3;

/// The wait before each further attempt, so a server answering 5xx is not asked again at once. Tests wait 1 ms.
const RETRY_PAUSE: Duration = if cfg!(test) {
    Duration::from_millis(1)
} else {
    Duration::from_secs(2)
};

/// The cap on an entry whose expected size is unknown, as when `$BMAC_LAUNCH_HASHES` replaced its hash.
const UNKNOWN_SIZE_CAP: u64 = 256 * 1024 * 1024;

const ALLOW_OVERRIDE: bool = cfg!(debug_assertions);

/// One download of the sources table: a zip archive with [`Archive::entries`], or a plain file with
/// [`Archive::file`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    /// The file name it is downloaded under: a letter or digit, then letters, digits, `.`, `_` or `-`.
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
    /// A plain folder name under [`LAUNCH_FILES_DIR`] that the entries fill and that is replaced whole, or `None`
    /// to place each entry's file on its own. Every entry's file is directly in the folder, and every file a recipe
    /// checks by hash in the folder is among them, so the replacement drops none.
    #[serde(default)]
    pub folder: Option<String>,
    /// Empty for a plain file.
    #[serde(default)]
    pub entries: Vec<Entry>,
    /// For a plain file, not a zip: where it goes under [`LAUNCH_FILES_DIR`], a file a recipe checks by hash.
    #[serde(default)]
    pub file: Option<String>,
}

/// One entry an archive yields.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The entry's exact name in the zip.
    pub entry: String,
    /// Where it goes under [`LAUNCH_FILES_DIR`]: a file a recipe checks by hash.
    pub file: String,
}

/// The graphics set's folder under [`LAUNCH_FILES_DIR`], also the folder its files sit in inside `mvk-angle.zip`.
const MVK_ANGLE: &str = "mvk-angle";

/// The graphics set's files under [`LAUNCH_FILES_DIR`], each also its entry's exact name in `mvk-angle.zip`
/// (ADR-016, "`mvk-angle.zip`"). The zip's `__MACOSX/` entries are not listed, so they are never read.
fn mvk_angle_files() -> Vec<&'static str> {
    REQUIRED_LAUNCH_FILES
        .into_iter()
        .filter(|file| in_folder(MVK_ANGLE, file).is_some())
        .collect()
}

/// The archives compiled into bmac.
pub fn builtin() -> Vec<Archive> {
    vec![
        Archive {
            name: "PlayFabMultiplayer-1.9.5-android.zip".to_owned(),
            // ADR-016, "Hosts": Microsoft's own release of PlayFab 1.9.5 for Android.
            url: "https://github.com/PlayFab/PlayFabMultiplayer/releases/download/v1.9.5/\
                  Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip"
                .to_owned(),
            // ADR-015, "Release archives with known hashes"; ADR-016, "The archives".
            size: 20_552_544,
            sha256: "e70add39aac064af3f0d73844091d4ac60fea114256748ddd09e1e5ea0221541".to_owned(),
            folder: None,
            entries: vec![Entry {
                entry: "bin/arm64-v8a/libPlayFabMultiplayer.so".to_owned(),
                file: "mods/patches/libPlayFabMultiplayer.so".to_owned(),
            }],
            file: None,
        },
        Archive {
            name: "mvk-angle.zip".to_owned(),
            // ADR-016, "Hosts": upstream's graphics set, minecraft-linux/angle's release mvk-angle-exp1. ADR-015
            // decision 3: fetched by hash at setup, never hosted by bmac.
            url: "https://github.com/minecraft-linux/angle/releases/download/mvk-angle-exp1/mvk-angle.zip"
                .to_owned(),
            // ADR-016, "The archives".
            size: 9_464_213,
            sha256: "0749de0e49e9322228e36bcf1b22109f9b18e4de45072929816c862a950a57e0".to_owned(),
            folder: Some(MVK_ANGLE.to_owned()),
            entries: mvk_angle_files()
                .into_iter()
                .map(|file| Entry {
                    entry: file.to_owned(),
                    file: file.to_owned(),
                })
                .collect(),
            file: None,
        },
        Archive {
            name: "libmcpelauncher-updates-bmac-1.so".to_owned(),
            // docs/upstream/compat-mod.md, "Release `bmac-1`": bmac's build of the compatibility mod (ADR-015
            // decisions 2 and 5), never upstream's prebuilt release.
            url: "https://github.com/Riftal-Games/mcpelauncher-updates/releases/download/bmac-1/\
                  libmcpelauncher-updates.so"
                .to_owned(),
            size: 1_002_672,
            sha256: "e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b".to_owned(),
            folder: None,
            entries: Vec::new(),
            file: Some("mods/libmcpelauncher-updates.so".to_owned()),
        },
    ]
}

/// A checked sources table, each entry paired with what its recipe expects, and the hosts it may reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sources {
    archives: Vec<(Archive, Vec<HashedFile>)>,
    allowed_hosts: Vec<String>,
    http_origins: Vec<String>,
}

impl Sources {
    /// [`builtin`], or `$BMAC_LAUNCH_SOURCES` in a debug build, checked against this build's recipes.
    pub fn for_this_build() -> Result<Self, FetchError> {
        sources_from(
            std::env::var_os(SOURCES_ENV),
            ALLOW_OVERRIDE,
            launch::hashed_launch_files()?,
        )
    }

    /// The archive names, in table order.
    pub fn archives(&self) -> impl Iterator<Item = &str> {
        self.archives
            .iter()
            .map(|(archive, _)| archive.name.as_str())
    }
}

fn sources_from(
    override_file: Option<OsString>,
    allow_override: bool,
    expected: Vec<HashedFile>,
) -> Result<Sources, FetchError> {
    let Some(file) = override_file.filter(|file| allow_override && !file.is_empty()) else {
        let hosts = BUILTIN_HOSTS
            .iter()
            .map(|host| (*host).to_owned())
            .collect();
        return checked(builtin(), &expected, hosts, Vec::new());
    };
    let bad = |reason: String| FetchError::BadSources { reason };
    let file = PathBuf::from(file);
    if !file.is_absolute() {
        return Err(bad("the path must be absolute".to_owned()));
    }
    let text = fs::read_to_string(&file).map_err(|error| bad(error.to_string()))?;
    // serde's message can quote a value from the file, a URL included, so only the position is kept.
    let archives: Vec<Archive> = serde_json::from_str(&text).map_err(|error| {
        bad(format!(
            "not a sources table at line {} column {}",
            error.line(),
            error.column()
        ))
    })?;
    overridden(archives, &expected)
}

/// `archives` as a replacement table: its URLs' hosts are the allowed hosts, and their origins may be plain http.
fn overridden(archives: Vec<Archive>, expected: &[HashedFile]) -> Result<Sources, FetchError> {
    let mut hosts = Vec::new();
    for archive in &archives {
        let host = archive
            .url
            .parse::<Uri>()
            .ok()
            .and_then(|uri| uri.host().map(str::to_ascii_lowercase))
            .ok_or_else(|| FetchError::BadSources {
                reason: format!("{:?} has no usable URL", archive.name),
            })?;
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    let origins = archives.iter().map(|archive| archive.url.clone()).collect();
    checked(archives, expected, hosts, origins)
}

/// Refuses a table with a name that is not a plain file name, a malformed hash, a zip with no entries, a plain file
/// with entries or a folder, a file no recipe checks by hash, or that two recipes expect different builds of, a
/// file placed twice, or a folder that is not a plain name or that its archive would not fill (see
/// [`Archive::folder`]).
fn checked(
    archives: Vec<Archive>,
    expected: &[HashedFile],
    allowed_hosts: Vec<String>,
    http_origins: Vec<String>,
) -> Result<Sources, FetchError> {
    let bad = |reason: String| FetchError::BadSources { reason };
    let mut paired = Vec::with_capacity(archives.len());
    let mut placed: Vec<String> = Vec::new();
    for archive in archives {
        let name = &archive.name;
        if !install::plain_name(name) {
            return Err(bad(format!("{name:?} is not a plain file name")));
        }
        if paired
            .iter()
            .any(|(known, _): &(Archive, _)| known.name == *name)
        {
            return Err(bad(format!("{name:?} is listed twice")));
        }
        if hex_digest(&archive.sha256).is_none() {
            return Err(bad(format!("{name:?} has no lowercase sha256")));
        }
        let targets: Vec<&String> = match &archive.file {
            None if archive.entries.is_empty() => {
                return Err(bad(format!("{name:?} has no entries")));
            }
            None => archive.entries.iter().map(|entry| &entry.file).collect(),
            Some(_) if !archive.entries.is_empty() => {
                return Err(bad(format!("{name:?} is a plain file and has entries")));
            }
            Some(_) if archive.folder.is_some() => {
                return Err(bad(format!("{name:?} is a plain file and fills a folder")));
            }
            Some(file) => vec![file],
        };
        let mut files = Vec::with_capacity(targets.len());
        for target in targets {
            let mut named = expected.iter().filter(|file| file.file == *target);
            let file = named
                .next()
                .ok_or_else(|| bad(format!("no recipe checks {target} by hash")))?;
            if named.any(|other| other.sha256 != file.sha256 || other.size != file.size) {
                return Err(FetchError::ConflictingRecipes { file: file.file });
            }
            if placed.contains(target) {
                return Err(bad(format!("{target} is placed twice")));
            }
            placed.push(target.clone());
            files.push(file.clone());
        }
        if let Some(folder) = &archive.folder {
            check_folder(&archive, folder, expected).map_err(bad)?;
        }
        paired.push((archive, files));
    }
    Ok(Sources {
        archives: paired,
        allowed_hosts,
        http_origins,
    })
}

fn check_folder(archive: &Archive, folder: &str, expected: &[HashedFile]) -> Result<(), String> {
    let name = &archive.name;
    if !install::plain_name(folder) {
        return Err(format!(
            "{name:?} fills {folder:?}, not a plain folder name"
        ));
    }
    for entry in &archive.entries {
        if in_folder(folder, &entry.file).is_none() {
            return Err(format!("{name:?} places {} outside {folder}", entry.file));
        }
    }
    let left_out = expected.iter().find(|file| {
        in_folder(folder, file.file).is_some()
            && !archive.entries.iter().any(|entry| entry.file == file.file)
    });
    match left_out {
        Some(file) => Err(format!("{name:?} replaces {folder} without {}", file.file)),
        None => Ok(()),
    }
}

/// The file name of `file` when it is directly in `folder`.
fn in_folder<'a>(folder: &str, file: &'a str) -> Option<&'a str> {
    file.strip_prefix(folder)?
        .strip_prefix('/')
        .filter(|name| !name.is_empty() && !name.contains('/'))
}

fn hex_digest(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let mut digest = [0u8; 32];
    for (byte, pair) in digest.iter_mut().zip(text.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).ok()?;
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(digest)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event<'a> {
    /// Bytes of `archive` on disk so far, at most every [`PROGRESS_INTERVAL`], the last one with `done == size`.
    /// For a substitute library, `archive` is the library's file name and the bytes are the library's own.
    Progress {
        archive: &'a str,
        done: u64,
        size: u64,
    },
}

/// Places every file of `sources` under `<data_dir>/launch-files`, fetching only archives with a file missing or
/// not the expected build. Stops at the first archive that fails. Setting `cancel` stops a download and keeps its
/// `.part`.
pub fn fetch(
    http: &Http,
    data_dir: &Path,
    sources: &Sources,
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
) -> Result<(), FetchError> {
    for (archive, files) in &sources.archives {
        fetch_archive(http, data_dir, sources, archive, files, on_event, cancel)?;
    }
    Ok(())
}

fn fetch_archive(
    http: &Http,
    data_dir: &Path,
    sources: &Sources,
    archive: &Archive,
    files: &[HashedFile],
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
) -> Result<(), FetchError> {
    let launch_files = data_dir.join(LAUNCH_FILES_DIR);
    let needed = needed(&launch_files, archive, files);
    if needed.is_empty() {
        return Ok(());
    }

    let target = data_dir
        .join(DOWNLOADS_DIR)
        .join(ARCHIVES_DIR)
        .join(&archive.name);
    // A run killed before it deleted a downloaded archive left it whole: as a `.part` it is checked again, not
    // fetched again.
    if fs::symlink_metadata(&target).is_ok_and(|meta| meta.is_file()) {
        fs::rename(&target, part(&target)).map_err(|source| FetchError::Write {
            path: part(&target),
            source,
        })?;
    }
    download_archive(http, sources, archive, &target, on_event, cancel)?;
    let entries = archive.entries.iter().zip(files);
    let placed = match (&archive.file, &archive.folder) {
        (Some(_), _) => needed
            .iter()
            .try_for_each(|file| place_plain(&target, &launch_files, file)),
        (None, Some(folder)) => {
            extract_folder(&target, &launch_files, folder, &entries.collect::<Vec<_>>())
        }
        (None, None) => {
            let needed: Vec<_> = entries.filter(|(_, file)| needed.contains(file)).collect();
            extract(&target, &launch_files, &needed)
        }
    };
    let removed = fs::remove_file(&target);
    placed?;
    removed.map_err(|source| FetchError::Write {
        path: target,
        source,
    })
}

/// Those of `archive`'s `files` that are missing or not the expected build. When there are none, removes what a killed
/// run or an old set the last swap could not delete left at the folder's temp path.
fn needed<'a>(
    launch_files: &Path,
    archive: &Archive,
    files: &'a [HashedFile],
) -> Vec<&'a HashedFile> {
    let needed: Vec<&HashedFile> = files
        .iter()
        .filter(|file| !in_place(launch_files, file))
        .collect();
    if let (true, Some(folder)) = (needed.is_empty(), &archive.folder) {
        // Failing to remove it costs only disk space, and the next fetch tries again.
        let _ = remove_any(&folder_temp(launch_files, folder));
    }
    needed
}

fn part(target: &Path) -> PathBuf {
    let mut part = target.to_path_buf();
    part.as_mut_os_string().push(".part");
    part
}

/// The file is there, of the expected size when that is known, with the expected hash. Anything unreadable is not
/// in place, so the fetch replaces it.
fn in_place(launch_files: &Path, file: &HashedFile) -> bool {
    file_matches(&launch_files.join(file.file), &file.sha256, file.size)
}

/// `path` is a file of `size` bytes, when that is known, with the lowercase sha256 `sha256`. Anything unreadable
/// does not match.
fn file_matches(path: &Path, sha256: &str, size: Option<u64>) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file()
        && size.is_none_or(|size| meta.len() == size)
        && launch::sha256_hex(path).is_ok_and(|hex| hex == sha256)
}

/// Turns byte counts of `name` into [`Event::Progress`], at most every [`PROGRESS_INTERVAL`] and once at `size`.
/// With no known size there is nothing to give a share of, so nothing is sent.
fn progress_events<'e>(
    name: &'e str,
    size: Option<u64>,
    on_event: &'e mut dyn FnMut(Event<'_>),
) -> impl FnMut(u64) + 'e {
    let mut last = Instant::now();
    let mut finished = false;
    move |done: u64| {
        let Some(size) = size else {
            return;
        };
        let now = Instant::now();
        let complete = done >= size;
        if finished || !(complete || now.saturating_duration_since(last) >= PROGRESS_INTERVAL) {
            return;
        }
        last = now;
        finished = complete;
        on_event(Event::Progress {
            archive: name,
            done,
            size,
        });
    }
}

fn download_archive(
    http: &Http,
    sources: &Sources,
    archive: &Archive,
    target: &Path,
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
) -> Result<(), FetchError> {
    let allowed_hosts: Vec<&str> = sources.allowed_hosts.iter().map(String::as_str).collect();
    let http_origins: Vec<&str> = sources.http_origins.iter().map(String::as_str).collect();
    let user_agent = http::user_agent();
    let request = Download {
        url: &archive.url,
        user_agent: &user_agent,
        headers: &[],
        size: archive.size,
        digest: hex_digest(&archive.sha256).map(Digest::Sha256),
        http_origins: &http_origins,
        allowed_hosts: Some(&allowed_hosts),
    };
    let mut progress = progress_events(&archive.name, Some(archive.size), on_event);
    let mut attempt = 1;
    loop {
        match download::download(http, &request, target, &mut progress, cancel) {
            Err(DownloadError::Http(error)) if attempt < ATTEMPTS && transient(&error) => {
                attempt += 1;
                std::thread::sleep(RETRY_PAUSE);
            }
            result => {
                return result.map_err(|error| FetchError::Download {
                    archive: archive.name.clone(),
                    error,
                });
            }
        }
    }
}

/// A failure the same request may not meet again: a dropped or stalled connection, or a server error.
fn transient(error: &HttpError) -> bool {
    match error {
        HttpError::Timeout | HttpError::Connect | HttpError::Io(_) => true,
        HttpError::Status(status) => *status >= 500,
        _ => false,
    }
}

/// Places each of `needed` from the checked archive at `archive`, each file renamed into place on its own.
fn extract(
    archive: &Path,
    launch_files: &Path,
    needed: &[(&Entry, &HashedFile)],
) -> Result<(), FetchError> {
    let mut zip = open(archive)?;
    for (entry, file) in needed {
        place(&mut zip, entry, file, launch_files).map_err(|error| error.into_fetch(archive))?;
    }
    Ok(())
}

/// Writes every one of `entries` into a temp sibling of `<launch_files>/<folder>` and swaps it in only once all
/// of them check. Whatever the temp path holds afterwards, a failed set or the previous folder, is removed when it
/// can be.
fn extract_folder(
    archive: &Path,
    launch_files: &Path,
    folder: &str,
    entries: &[(&Entry, &HashedFile)],
) -> Result<(), FetchError> {
    let mut zip = open(archive)?;
    let target = launch_files.join(folder);
    let temp = folder_temp(launch_files, folder);
    let write_error = |path: &Path| {
        let path = path.to_path_buf();
        move |source| FetchError::Write { path, source }
    };
    fs::create_dir_all(launch_files).map_err(write_error(launch_files))?;
    // A run killed while writing the set leaves it behind.
    remove_any(&temp).map_err(write_error(&temp))?;
    fs::create_dir(&temp).map_err(write_error(&temp))?;
    let written = entries.iter().try_for_each(|(entry, file)| {
        let name = in_folder(folder, file.file).unwrap_or(file.file);
        write_entry(&mut zip, entry, file, &temp.join(name))
            .map_err(|error| error.into_fetch(archive))
    });
    let swapped = written.and_then(|()| swap_in(&temp, &target).map_err(write_error(&target)));
    // After a swap the temp path holds the old set; the set in place is already whole, so a failed delete is left
    // for the next run to clear rather than failing this fetch.
    let _ = remove_any(&temp);
    swapped
}

/// Where a folder archive writes its set before swapping it in: a dot-named sibling of the folder.
fn folder_temp(launch_files: &Path, folder: &str) -> PathBuf {
    launch_files.join(format!(".{folder}.fetch"))
}

/// Puts the folder `temp` at `target`. Anything already at `target`, a folder or a link to one, is exchanged with
/// `temp` in one rename, so `target` is never missing and holds either set whole.
fn swap_in(temp: &Path, target: &Path) -> io::Result<()> {
    if fs::symlink_metadata(target).is_ok() {
        Ok(renameat_with(
            CWD,
            temp,
            CWD,
            target,
            RenameFlags::EXCHANGE,
        )?)
    } else {
        fs::rename(temp, target)
    }
}

/// Removes the file, link or folder at `path`, never following a link. Nothing there is no error.
fn remove_any(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
    }
}

/// The archive at `archive`, refused if two entries share a name: that means different things to different
/// readers.
fn open(archive: &Path) -> Result<ZipArchive<BufReader<File>>, FetchError> {
    let file = File::open(archive)
        .map_err(|error| archive_error(archive, ArchiveProblem::Read(ZipError::Io(error))))?;
    let zip = ZipArchive::new(BufReader::new(file))
        .map_err(|error| archive_error(archive, ArchiveProblem::Read(error)))?;
    if zip.has_duplicate_names() {
        return Err(archive_error(archive, ArchiveProblem::DuplicateNames));
    }
    Ok(zip)
}

fn archive_error(archive: &Path, problem: ArchiveProblem) -> FetchError {
    FetchError::Archive {
        archive: archive
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        problem,
    }
}

enum Placed {
    Archive(ArchiveProblem),
    Fetch(FetchError),
}

impl Placed {
    fn into_fetch(self, archive: &Path) -> FetchError {
        match self {
            Self::Archive(problem) => archive_error(archive, problem),
            Self::Fetch(error) => error,
        }
    }
}

fn place(
    zip: &mut ZipArchive<BufReader<File>>,
    entry: &Entry,
    file: &HashedFile,
    launch_files: &Path,
) -> Result<(), Placed> {
    place_with(file, launch_files, |temp| {
        write_entry(zip, entry, file, temp)
    })
}

/// Places the checked plain file `downloaded` as `file`. The download stays where it is, for the caller to delete.
fn place_plain(
    downloaded: &Path,
    launch_files: &Path,
    file: &HashedFile,
) -> Result<(), FetchError> {
    let unreadable = |error| archive_error(downloaded, ArchiveProblem::Read(ZipError::Io(error)));
    let reader = File::open(downloaded).map_err(unreadable)?;
    place_with(file, launch_files, |temp| write_file(reader, file, temp))
        .map_err(|error| error.into_fetch(downloaded))
}

/// Has `write` fill a temp sibling of `file`'s target, then renames it into place.
fn place_with(
    file: &HashedFile,
    launch_files: &Path,
    write: impl FnOnce(&Path) -> Result<(), Placed>,
) -> Result<(), Placed> {
    let target = launch_files.join(file.file);
    let dir = target.parent().unwrap_or(launch_files);
    fs::create_dir_all(dir).map_err(placed_write_error(dir))?;
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(".{file_name}.fetch"));
    write(&temp)?;
    fs::rename(&temp, &target).map_err(|error| {
        let _ = fs::remove_file(&temp);
        placed_write_error(&target)(error)
    })
}

fn placed_write_error(path: &Path) -> impl FnOnce(io::Error) -> Placed {
    let path = path.to_path_buf();
    move |source| Placed::Fetch(FetchError::Write { path, source })
}

/// Writes the zip's `entry` to a new file at `path`, read only up to the expected size, as the archive is untrusted
/// input whatever its hash. Leaves the file only if it is the build `file` expects.
fn write_entry(
    zip: &mut ZipArchive<BufReader<File>>,
    entry: &Entry,
    file: &HashedFile,
    path: &Path,
) -> Result<(), Placed> {
    let missing = || {
        Placed::Archive(ArchiveProblem::MissingEntry {
            entry: entry.entry.clone(),
        })
    };
    let index = zip.index_for_name(&entry.entry).ok_or_else(missing)?;
    let options = ZipReadOptions::new().enforce_header_consistency(true);
    let reader = zip
        .by_index_with_options(index, options)
        .map_err(|error| Placed::Archive(ArchiveProblem::Read(error)))?;
    if !reader.is_file() {
        return Err(missing());
    }
    let cap = file.size.unwrap_or(UNKNOWN_SIZE_CAP);
    let too_large = || {
        Placed::Archive(ArchiveProblem::TooLarge {
            entry: entry.entry.clone(),
            limit: cap,
        })
    };
    if reader.size() > cap {
        return Err(too_large());
    }

    let result = match write_hashed(reader, cap, path) {
        Ok((length, _)) if length > cap => Err(too_large()),
        Ok((length, hex)) if file.size.is_none_or(|size| size == length) && hex == file.sha256 => {
            Ok(())
        }
        Ok(_) => Err(Placed::Fetch(FetchError::WrongBuild {
            role: file.role,
            file: file.file,
        })),
        Err(Copy::Read(error)) => Err(Placed::Archive(ArchiveProblem::Read(ZipError::Io(error)))),
        Err(Copy::Write(error)) => Err(placed_write_error(path)(error)),
    };
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

/// Writes `reader`, a downloaded plain file, to a new file at `path`, read only up to the expected size. Leaves the
/// file only if it is the build `file` expects.
fn write_file(reader: impl Read, file: &HashedFile, path: &Path) -> Result<(), Placed> {
    let cap = file.size.unwrap_or(UNKNOWN_SIZE_CAP);
    let result = match write_hashed(reader, cap, path) {
        Ok((length, hex))
            if length <= cap
                && file.size.is_none_or(|size| size == length)
                && hex == file.sha256 =>
        {
            Ok(())
        }
        Ok(_) => Err(Placed::Fetch(FetchError::WrongBuild {
            role: file.role,
            file: file.file,
        })),
        Err(Copy::Read(error)) => Err(Placed::Archive(ArchiveProblem::Read(ZipError::Io(error)))),
        Err(Copy::Write(error)) => Err(placed_write_error(path)(error)),
    };
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

enum Copy {
    Read(io::Error),
    Write(io::Error),
}

/// Copies at most `cap + 1` bytes of `reader` to a new `temp`, removing any left by an earlier run, and returns
/// the byte count and the lowercase sha256 of what was read. One byte past the cap is enough to tell an entry is
/// larger than expected.
fn write_hashed(reader: impl Read, cap: u64, temp: &Path) -> Result<(u64, String), Copy> {
    match fs::remove_file(temp) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(Copy::Write(error)),
        _ => {}
    }
    // `create_new` never follows a link someone put at the temp path after the removal.
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .map_err(Copy::Write)?;
    let mut reader = reader.take(cap.saturating_add(1));
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut length = 0u64;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(Copy::Read(error)),
        };
        hasher.update(&buffer[..read]);
        out.write_all(&buffer[..read]).map_err(Copy::Write)?;
        length += read as u64;
    }
    out.sync_all().map_err(Copy::Write)?;
    let hex = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((length, hex))
}

/// What was wrong with a downloaded archive whose hash matched.
#[derive(Debug)]
pub enum ArchiveProblem {
    Read(ZipError),
    DuplicateNames,
    /// No file entry of this exact name.
    MissingEntry {
        entry: String,
    },
    /// The entry holds more than the file it yields may have.
    TooLarge {
        entry: String,
        limit: u64,
    },
}

impl fmt::Display for ArchiveProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(error) => write!(f, "could not be read: {error}"),
            Self::DuplicateNames => f.write_str("has two entries of one name"),
            Self::MissingEntry { entry } => write!(f, "has no file {entry}"),
            Self::TooLarge { entry, limit } => {
                write!(f, "holds more than {limit} bytes in {entry}")
            }
        }
    }
}

/// Why a fetch failed. Holds no URL.
#[derive(Debug)]
#[non_exhaustive]
pub enum FetchError {
    /// The recipes could not be read, as when `$BMAC_LAUNCH_HASHES` is unusable.
    Launch(LaunchError),
    /// `$BMAC_LAUNCH_SOURCES` could not be used (debug builds only), or the table is malformed.
    BadSources {
        reason: String,
    },
    Download {
        archive: String,
        error: DownloadError,
    },
    Archive {
        archive: String,
        problem: ArchiveProblem,
    },
    /// Two launch recipes expect different builds of this file under [`LAUNCH_FILES_DIR`], so no one fetch can
    /// satisfy both.
    ConflictingRecipes {
        file: &'static str,
    },
    /// An extracted file is not the build its recipe expects. Nothing was placed.
    WrongBuild {
        role: Role,
        file: &'static str,
    },
    Write {
        path: PathBuf,
        source: io::Error,
    },
    /// A substitute library is missing or not the expected build, and no Google account is stored to fetch it
    /// with.
    SignInNeeded {
        role: Role,
        file: &'static str,
    },
    /// Asking Google Play for a substitute library's version failed: it asks for its terms first, offers no
    /// download, or gave a plan without the native split.
    Plan {
        role: Role,
        file: &'static str,
        error: DeliveryError,
    },
    /// A substitute library could not be read out of its version's native split.
    Entry {
        role: Role,
        file: &'static str,
        error: RemoteZipError,
    },
    /// A folder a substitute library goes in is a symbolic link.
    LinkedFolder {
        path: PathBuf,
    },
}

impl From<LaunchError> for FetchError {
    fn from(error: LaunchError) -> Self {
        Self::Launch(error)
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Launch(error) => write!(f, "{error}"),
            Self::BadSources { reason } => {
                write!(f, "could not use the launch files' sources: {reason}")
            }
            Self::Download { archive, error } => write!(f, "{archive}: {error}"),
            Self::Archive { archive, problem } => write!(f, "{archive} {problem}"),
            Self::ConflictingRecipes { file } => {
                write!(f, "two launch recipes expect different builds of {file}")
            }
            Self::WrongBuild { role, file } => write!(
                f,
                "a fetched launch file is not the expected build: {role} ({})",
                file.rsplit('/').next().unwrap_or(file)
            ),
            Self::Write { path, source } => {
                write!(f, "could not write {}: {source}", path.display())
            }
            Self::SignInNeeded { role, file } => write!(
                f,
                "a Google sign-in is needed for the rest of the launch files: {role} ({file})"
            ),
            Self::Plan { role, file, error } => {
                write!(f, "could not fetch {role} ({file}): {error}")
            }
            Self::Entry { role, file, error } => {
                write!(f, "could not fetch {role} ({file}): {error}")
            }
            Self::LinkedFolder { path } => write!(
                f,
                "{} is a symbolic link; bmac writes launch files only to a real folder",
                path.display()
            ),
        }
    }
}

impl std::error::Error for FetchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Launch(error) => Some(error),
            Self::Download { error, .. } => Some(error),
            Self::Write { source, .. } => Some(source),
            Self::Plan { error, .. } => Some(error),
            Self::Entry { error, .. } => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
