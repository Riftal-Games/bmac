//! Downloads a game version from Google Play into `<data dir>/versions/<versionName>/` (ADR-002 steps 5 and 6):
//! the plan from [`delivery::plan`], each APK through [`download::download`] into
//! `<data dir>/downloads/<versionName>/`, then [`extract::extract_version`], then the APKs are deleted.
//!
//! A version folder that is there but incomplete (see [`installed::is_complete`]) holds only partial game files:
//! it is moved aside and deleted before Google is asked, and the version is downloaded again. A complete one is
//! refused as already installed.
//!
//! A failed run leaves no version folder and no `.apk` file. When a download fails, finished APKs go back to
//! `<file>.part`, which the next run checks again without fetching it, and a partly downloaded `.part` is resumed.
//! When the files themselves are at fault (another version, or an extraction that refuses them), the whole
//! download folder goes, so the next run fetches them again. Errors and events hold no URL or cookie.
//!
//! [`make_ready`] downloads a version and then the launch files its recipe needs, as one download.

mod ready;
#[cfg(test)]
mod tests;

pub use ready::{ReadyError, make_ready};

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::apk::{self, extract::ExtractError, extract::Limits};
use crate::download::{self, Download, DownloadError, NoDigest};
use crate::endpoints::Google;
use crate::google::play::delivery::{self, DeliveryError, Plan};
use crate::http::Http;
use crate::installed;
use crate::keychain::TokenStore;
use crate::paths;
use rustix::io::Errno;
use rustix::process::{Pid, test_kill_process};

/// The folder under the data folder that holds one folder of APKs per version being downloaded.
pub const DOWNLOADS_DIR: &str = "downloads";

/// The shortest time between two progress events of one file.
pub const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);

/// ADR-006 decision 7, as upstream sends with the download cookie: for every file Google Play delivers, a substitute
/// library's split included.
pub(crate) const DOWNLOAD_USER_AGENT: &str =
    "AndroidDownloadManager/6.0.1 (Linux; U; Android 6.0.1; DIY_D001 Build/DSKTOP)";

/// `apk::extract` names its temp folders `.extract-<version>-<pid>-<n>`.
const EXTRACT_PREFIX: &str = ".extract-";

#[derive(Debug)]
pub enum Event<'a> {
    /// What the download fetches is known: `files` files of `total` bytes in all, the APKs of Google's plan and, with
    /// [`make_ready`], the launch files still needed. Sent once, before the first [`Event::File`].
    Planned {
        files: usize,
        total: u64,
    },
    /// A file's download starts: an APK, or a launch file named by its source id (see [`make_ready`]). `no_digest`
    /// says why only its size can be checked.
    File {
        name: &'a str,
        size: u64,
        no_digest: Option<&'a NoDigest>,
    },
    /// Bytes of the file on disk: at most one event per [`PROGRESS_INTERVAL`], and one when it is complete.
    Progress {
        name: &'a str,
        done: u64,
        size: u64,
    },
    Extracting,
    /// The version is installed, but `files` APKs in `folder` could not be deleted.
    NotDeleted {
        files: usize,
        folder: &'a Path,
    },
}

/// Downloads `name`, the version list's name for `version_code`, and returns its folder, the one to pass as
/// `-dg`. Refuses before asking Google if the folder is complete, replaces it if it is not, and fails with the
/// terms message while Google asks for terms (never accepting them).
#[allow(clippy::too_many_arguments)]
pub fn download_version(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
    data_dir: &Path,
    name: &str,
    version_code: u64,
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
) -> Result<PathBuf, InstallError> {
    download_version_with(
        http,
        google,
        store,
        data_dir,
        name,
        version_code,
        on_event,
        cancel,
        &free_space,
    )
}

/// [`download_version`] with the free disk space read through `free_space`, so tests can choose it.
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn download_version_with(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
    data_dir: &Path,
    name: &str,
    version_code: u64,
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
    free_space: &dyn Fn(&Path) -> io::Result<u64>,
) -> Result<PathBuf, InstallError> {
    check_folders(data_dir, name)?;
    make_room(&paths::versions_dir(data_dir), name)?;
    let plan = delivery::plan(http, google, store, version_code).map_err(InstallError::Plan)?;
    on_event(Event::Planned {
        files: plan.files().count(),
        total: plan.total_size(),
    });
    install_planned(http, &plan, data_dir, name, on_event, cancel, free_space)
}

/// Refuses a name that is not a plain folder name, and a link at any folder the download writes to.
fn check_folders(data_dir: &Path, name: &str) -> Result<(), InstallError> {
    if !plain_name(name) {
        return Err(InstallError::BadName);
    }
    let versions = paths::versions_dir(data_dir);
    let downloads = data_dir.join(DOWNLOADS_DIR);
    let folder = downloads.join(name);
    for (path, folder) in [
        (data_dir, "data"),
        (&versions, "versions"),
        (&downloads, "downloads"),
        (&folder, "download"),
    ] {
        if fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink()) {
            return Err(InstallError::LinkedFolder { folder });
        }
    }
    Ok(())
}

/// Downloads and extracts what `plan` offers, once [`check_folders`] and [`make_room`] have passed.
fn install_planned(
    http: &Http,
    plan: &Plan,
    data_dir: &Path,
    name: &str,
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
    free_space: &dyn Fn(&Path) -> io::Result<u64>,
) -> Result<PathBuf, InstallError> {
    let folder = data_dir.join(DOWNLOADS_DIR).join(name);
    let apks: Vec<PathBuf> = plan.files().map(|file| folder.join(file.name())).collect();
    let result = fetch_all(http, plan, &apks, on_event, cancel)
        .and_then(|()| extract(plan, name, &apks, data_dir, on_event, free_space));
    match &result {
        Ok(_) => {
            let files = remove_apks(&apks);
            if files > 0 {
                on_event(Event::NotDeleted {
                    files,
                    folder: &folder,
                });
            }
            let _ = fs::remove_dir(&folder);
        }
        // `folder` was checked not to be a link, and `remove_dir_all` follows none inside it.
        Err(InstallError::WrongVersion | InstallError::Extract(_)) => {
            let _ = fs::remove_dir_all(&folder);
        }
        Err(_) => {
            for apk in &apks {
                if fs::rename(apk, part(apk)).is_err() {
                    let _ = fs::remove_file(apk);
                }
            }
        }
    }
    result
}

/// Refuses a complete or linked `versions/<name>`, and moves anything else there aside and deletes it, so the
/// extraction finds the name free. A failed delete is not an error, as the version's own name is already free.
fn make_room(versions: &Path, name: &str) -> Result<(), InstallError> {
    make_room_with(versions, name, &|_| {})
}

/// [`make_room`] with `before_rename` run on the version folder between its check and its move, so tests can
/// change it in that gap.
fn make_room_with(
    versions: &Path,
    name: &str,
    before_rename: &dyn Fn(&Path),
) -> Result<(), InstallError> {
    let target = versions.join(name);
    let Ok(meta) = fs::symlink_metadata(&target) else {
        return Ok(());
    };
    if meta.is_symlink() {
        return Err(InstallError::LinkedFolder { folder: "version" });
    }
    if installed::is_complete(&target) {
        return Err(InstallError::AlreadyInstalled {
            version: name.to_owned(),
        });
    }
    let aside = aside_path(versions, name);
    let write_error = |error| InstallError::Extract(ExtractError::Write(error));
    before_rename(&target);
    match fs::rename(&target, &aside) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(write_error(error)),
    }
    // Another process may have finished the version between the check and the rename.
    if installed::is_complete(&aside) {
        fs::rename(&aside, &target).map_err(write_error)?;
        return Err(InstallError::AlreadyInstalled {
            version: name.to_owned(),
        });
    }
    // What was moved may differ from what was checked, so its type is read again. Neither `remove_dir_all` nor
    // `remove_file` follows a link.
    let _ = if fs::symlink_metadata(&aside).is_ok_and(|moved| moved.is_dir()) {
        fs::remove_dir_all(&aside)
    } else {
        fs::remove_file(&aside)
    };
    Ok(())
}

/// A free path in `versions` to move the version folder `name` to before deleting it. It has the form of
/// `apk::extract`'s temp folders, `.extract-<name>-<pid>-<n>`, so a folder that cannot be deleted now is removed by
/// [`remove_stale_extractions`] in a later process.
pub(crate) fn aside_path(versions: &Path, name: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    loop {
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let aside = versions.join(format!("{EXTRACT_PREFIX}{name}-{pid}-{count}"));
        // rename(2) would replace an empty folder of that name, which may be a running extraction's.
        if fs::symlink_metadata(&aside).is_err() {
            return aside;
        }
    }
}

fn part(apk: &Path) -> PathBuf {
    let mut part = apk.to_path_buf();
    part.as_mut_os_string().push(".part");
    part
}

/// Deletes the APKs and returns how many are still there.
fn remove_apks(apks: &[PathBuf]) -> usize {
    apks.iter()
        .filter(|apk| {
            fs::remove_file(apk).is_err_and(|error| error.kind() != io::ErrorKind::NotFound)
        })
        .count()
}

fn fetch_all(
    http: &Http,
    plan: &Plan,
    apks: &[PathBuf],
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
) -> Result<(), InstallError> {
    let cookie = plan.cookie().map(|cookie| [("cookie", cookie.expose())]);
    let headers: &[(&str, &str)] = cookie.as_ref().map_or(&[], |cookie| cookie.as_slice());
    let http_origins = plan.http_origins();
    for (file, target) in plan.files().zip(apks) {
        // A run killed during extraction leaves checked APKs; as `.part` files they are checked again, not fetched.
        if fs::symlink_metadata(target).is_ok_and(|meta| meta.is_file()) {
            let _ = fs::rename(target, part(target));
        }
        let (name, size) = (file.name(), file.size());
        on_event(Event::File {
            name,
            size,
            no_digest: file.digest().err(),
        });
        let request = Download {
            url: file.url().expose(),
            user_agent: DOWNLOAD_USER_AGENT,
            headers,
            size,
            digest: file.digest().ok().copied(),
            http_origins: &http_origins,
            allowed_hosts: None,
        };
        let mut throttle = Throttle::new(Instant::now());
        let mut progress = |done| {
            if throttle.ready(Instant::now(), done >= size) {
                on_event(Event::Progress { name, done, size });
            }
        };
        download::download(http, &request, target, &mut progress, cancel).map_err(|error| {
            InstallError::Download {
                file: name.to_owned(),
                error,
            }
        })?;
    }
    Ok(())
}

fn extract(
    plan: &Plan,
    name: &str,
    apks: &[PathBuf],
    data_dir: &Path,
    on_event: &mut dyn FnMut(Event<'_>),
    free_space: &dyn Fn(&Path) -> io::Result<u64>,
) -> Result<PathBuf, InstallError> {
    // The folder is named after the base APK's versionName, so it must be the version asked for. An unreadable
    // APK is left to the extraction, which names the problem.
    if let Ok(info) = apk::read_info(&apks[0])
        && (info.version_name() != Some(name)
            || u64::from(info.version_code()) != plan.version_code())
    {
        return Err(InstallError::WrongVersion);
    }
    on_event(Event::Extracting);
    remove_stale_extractions(&paths::versions_dir(data_dir), &process_alive);
    let free = free_space(data_dir).map_err(InstallError::FreeSpace)?;
    apk::extract::extract_version(apks, data_dir, &limits_for(free))
        .map(|extracted| extracted.path)
        .map_err(InstallError::Extract)
}

/// Lets through one progress value per [`PROGRESS_INTERVAL`], counted from the file's start, and the first
/// complete one.
struct Throttle {
    last: Instant,
    finished: bool,
}

impl Throttle {
    fn new(start: Instant) -> Self {
        Self {
            last: start,
            finished: false,
        }
    }

    fn ready(&mut self, now: Instant, complete: bool) -> bool {
        if self.finished {
            return false;
        }
        if complete {
            self.finished = true;
            return true;
        }
        if now.saturating_duration_since(self.last) >= PROGRESS_INTERVAL {
            self.last = now;
            return true;
        }
        false
    }
}

/// The name becomes a folder name: `^[0-9A-Za-z][0-9A-Za-z._-]{0,63}$`, so never `.`, `..` or a path.
pub(crate) fn plain_name(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The pid in a `.extract-<version>-<pid>-<n>` name, or `None` for any other name.
fn extraction_pid(name: &str) -> Option<u32> {
    let mut parts = name.strip_prefix(EXTRACT_PREFIX)?.rsplitn(3, '-');
    let (count, pid, version) = (parts.next()?, parts.next()?, parts.next()?);
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if version.is_empty() || !digits(count) || !digits(pid) {
        return None;
    }
    pid.parse().ok()
}

/// Removes the temp folders a killed extraction left in `versions` (up to a game version's size each): real
/// folders named `.extract-<version>-<pid>-<n>` whose process is gone. A link, a file, any other name and the
/// folder of a running process stay. Returns how many were removed.
fn remove_stale_extractions(versions: &Path, alive: &dyn Fn(u32) -> bool) -> usize {
    let Ok(entries) = fs::read_dir(versions) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(extraction_pid) else {
            continue;
        };
        // `DirEntry::file_type` does not follow a link, and `remove_dir_all` follows none inside the folder.
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir
            && pid != std::process::id()
            && !alive(pid)
            && fs::remove_dir_all(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

/// `kill(pid, 0)`. Only "no such process" counts as gone. Anything else, a process of another user (`EPERM`)
/// included, and a pid that is not a valid process id, counts as alive, so when unsure the folder stays.
fn process_alive(pid: u32) -> bool {
    let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return true;
    };
    !matches!(test_kill_process(pid), Err(Errno::SRCH))
}

/// Bytes this user may still write on the volume holding `dir`.
fn free_space(dir: &Path) -> io::Result<u64> {
    let stat = rustix::fs::statfs(dir)?;
    Ok(stat.f_bavail.saturating_mul(u64::from(stat.f_bsize)))
}

/// The default limits, with the total capped at the free disk space.
fn limits_for(free: u64) -> Limits {
    let default = Limits::default();
    Limits {
        max_total_bytes: default.max_total_bytes.min(free),
        ..default
    }
}

/// Why a download failed. Holds no URL, cookie or token.
#[derive(Debug)]
pub enum InstallError {
    /// The version name is not a plain folder name.
    BadName,
    AlreadyInstalled {
        version: String,
    },
    /// A folder bmac writes to is a symbolic link: `folder` is `data`, `versions`, `downloads`, `download`,
    /// `version`, or `substitutes` for a substitute library's folder (see [`make_ready`]).
    LinkedFolder {
        folder: &'static str,
    },
    Plan(DeliveryError),
    Download {
        file: String,
        error: DownloadError,
    },
    /// The base APK's versionName or versionCode is not the version asked for.
    WrongVersion,
    FreeSpace(io::Error),
    Extract(ExtractError),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadName => f.write_str("the version name is not a plain name"),
            Self::AlreadyInstalled { version } => {
                write!(f, "game version {version} is already installed")
            }
            Self::LinkedFolder { folder } => write!(
                f,
                "the {folder} folder is a symbolic link; bmac writes game versions only to a real folder"
            ),
            Self::Plan(error) => write!(f, "{error}"),
            Self::Download { file, error } => write!(f, "{file}: {error}"),
            Self::WrongVersion => {
                f.write_str("the downloaded base APK is not the version asked for")
            }
            Self::FreeSpace(error) => write!(f, "could not read the free disk space: {error}"),
            Self::Extract(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for InstallError {}
