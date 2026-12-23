//! Folders in `versions` that are on their way out, and removing the ones that were left there.
//!
//! Two kinds of temp folder start with `.extract-`:
//! - `.extract-<version>-<pid>-<n>`, which `apk::extract` fills and then renames into place. Nothing marks it as in
//!   use but its pid, so it goes only when that process is gone, and never when it is this process.
//! - `.extract-<version>-<pid>-<n>-aside`, a version folder moved out of the way to be deleted. Its last part is no
//!   number, so it is never an extraction's. It is in use only while its [`VersionsLock`] is held, so whoever holds
//!   the lock next may delete it, whichever process made it.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use rustix::fs::OFlags;
use rustix::io::Errno;
use rustix::process::{Pid, test_kill_process};

/// `apk::extract` names its temp folders `.extract-<version>-<pid>-<n>`.
const EXTRACT_PREFIX: &str = ".extract-";

const ASIDE_SUFFIX: &str = "-aside";

/// The time between two tries for a lock that is held.
const LOCK_POLL: Duration = Duration::from_millis(50);

/// An exclusive `flock` on the `versions` folder, released when dropped or when the process ends. Moving a version
/// folder aside and removing leftovers both need it; an extraction does not hold it.
pub(crate) struct VersionsLock<'a> {
    versions: &'a Path,
    _folder: File,
}

impl<'a> VersionsLock<'a> {
    /// Tries for the lock until `give_up`, asked after each try that finds it held, says to stop: then `None`. A
    /// `versions` that is missing, or is a link, is an error.
    pub(crate) fn take_until(
        versions: &'a Path,
        mut give_up: impl FnMut() -> bool,
    ) -> io::Result<Option<Self>> {
        let folder = OpenOptions::new()
            .read(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::DIRECTORY).bits() as i32)
            .open(versions)?;
        loop {
            match folder.try_lock() {
                Ok(()) => {
                    return Ok(Some(Self {
                        versions,
                        _folder: folder,
                    }));
                }
                Err(TryLockError::WouldBlock) if give_up() => return Ok(None),
                Err(TryLockError::WouldBlock) => thread::sleep(LOCK_POLL),
                Err(TryLockError::Error(error)) => return Err(error),
            }
        }
    }

    /// A free path in `versions` to move the version folder `name` to before deleting it. Hold the lock until it is
    /// deleted or moved back: what is there after that is a leftover.
    pub(crate) fn aside_path(&self, name: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        loop {
            let count = COUNTER.fetch_add(1, Ordering::Relaxed);
            let aside = self.versions.join(format!(
                "{EXTRACT_PREFIX}{name}-{pid}-{count}{ASIDE_SUFFIX}"
            ));
            // An earlier process with the same pid may have left one.
            if fs::symlink_metadata(&aside).is_err() {
                return aside;
            }
        }
    }

    /// [`VersionsLock::remove_leftovers`], unless the lock is held or cannot be taken: the leftovers can wait.
    pub(crate) fn remove_leftovers_if_free(versions: &Path) {
        if let Ok(Some(lock)) = VersionsLock::take_until(versions, || true) {
            lock.remove_leftovers();
        }
    }

    /// Deletes what a killed extraction and a delete that was cut short or failed left in `versions`, up to a game
    /// version's size each. What cannot be deleted stays for the next call.
    pub(crate) fn remove_leftovers(&self) {
        self.remove_leftovers_unless(&process_alive);
    }

    /// [`VersionsLock::remove_leftovers`] with `alive` telling whether a pid's process runs. A link, a file and any
    /// other name stay. Returns how many folders were removed.
    pub(super) fn remove_leftovers_unless(&self, alive: &dyn Fn(u32) -> bool) -> usize {
        let Ok(entries) = fs::read_dir(self.versions) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let left = match name.to_str().and_then(TempFolder::parse) {
                Some(TempFolder::Aside) => true,
                Some(TempFolder::Extraction { pid }) => pid != std::process::id() && !alive(pid),
                None => false,
            };
            // `DirEntry::file_type` does not follow a link, and `remove_dir_all` follows none inside the folder.
            if left
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
                && fs::remove_dir_all(entry.path()).is_ok()
            {
                removed += 1;
            }
        }
        removed
    }
}

/// What a folder name in `versions` says of a temp folder.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TempFolder {
    Extraction { pid: u32 },
    Aside,
}

impl TempFolder {
    /// `None` for a name of neither form.
    pub(super) fn parse(name: &str) -> Option<Self> {
        let rest = name.strip_prefix(EXTRACT_PREFIX)?;
        let (rest, aside) = match rest.strip_suffix(ASIDE_SUFFIX) {
            Some(rest) => (rest, true),
            None => (rest, false),
        };
        let mut parts = rest.rsplitn(3, '-');
        let (count, pid, version) = (parts.next()?, parts.next()?, parts.next()?);
        let digits =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        if version.is_empty() || !digits(count) || !digits(pid) {
            return None;
        }
        let pid = pid.parse().ok()?;
        Some(if aside {
            Self::Aside
        } else {
            Self::Extraction { pid }
        })
    }
}

/// `kill(pid, 0)`. Only "no such process" counts as gone. Anything else, a process of another user (`EPERM`)
/// included, and a pid that is not a valid process id, counts as alive, so when unsure the folder stays.
pub(super) fn process_alive(pid: u32) -> bool {
    let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return true;
    };
    !matches!(test_kill_process(pid), Err(Errno::SRCH))
}
