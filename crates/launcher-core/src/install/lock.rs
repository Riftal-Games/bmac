//! One download of a version at a time, across processes: [`DownloadLock`].

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;

use super::{DOWNLOADS_DIR, InstallError};
use crate::download::DownloadError;

/// Each try after the first means that another download of the version ended in between, so a few are plenty.
const TRIES: usize = 10;

/// An exclusive `flock` on `<data dir>/downloads/<version>/`, released when dropped or when the process ends, so a
/// killed download blocks no later one.
///
/// Only the holder removes the folder, and only as its last act: a process that locked a folder already removed would
/// share the version with one that locked its successor.
pub(super) struct DownloadLock {
    path: PathBuf,
    folder: File,
}

impl DownloadLock {
    /// Makes the folder and takes its lock, or fails at once with [`DownloadError::InUse`] while it is held. Refuses a
    /// folder that is a link.
    pub(super) fn take(data_dir: &Path, name: &str) -> Result<Self, InstallError> {
        let failed = |error| InstallError::Download {
            file: name.to_owned(),
            error,
        };
        let path = data_dir.join(DOWNLOADS_DIR).join(name);
        for _ in 0..TRIES {
            match lock_folder(&path) {
                Ok(Some(folder)) => return Ok(Self { path, folder }),
                Ok(None) => {}
                Err(TryLockError::WouldBlock) => return Err(failed(DownloadError::InUse)),
                Err(TryLockError::Error(error)) => {
                    return Err(failed(DownloadError::Disk(error.kind())));
                }
            }
        }
        Err(failed(DownloadError::Disk(io::ErrorKind::NotFound)))
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Deletes what the folder holds. What cannot be deleted stays. A link is removed, never followed.
    pub(super) fn clear(&self) {
        let Ok(entries) = fs::read_dir(&self.path) else {
            return;
        };
        for entry in entries.flatten() {
            let _ = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                fs::remove_dir_all(entry.path())
            } else {
                fs::remove_file(entry.path())
            };
        }
    }
}

impl Drop for DownloadLock {
    fn drop(&mut self) {
        // `remove_dir` takes only an empty folder, so one with files to resume from stays, and `downloads` stays for
        // as long as another version has a folder there.
        if fs::remove_dir(&self.path).is_ok()
            && let Some(downloads) = self.path.parent()
        {
            let _ = fs::remove_dir(downloads);
        }
        // Closing the folder releases the lock only once no child process holds a copy of it, which one does between
        // its fork and its exec.
        let _ = self.folder.unlock();
    }
}

/// `None` when another process removed the folder before it was locked.
fn lock_folder(path: &Path) -> Result<Option<File>, TryLockError> {
    let gone = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    let opened = fs::create_dir_all(path).and_then(|()| {
        OpenOptions::new()
            .read(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::DIRECTORY).bits() as i32)
            .open(path)
    });
    let folder = match opened {
        Ok(folder) => folder,
        Err(error) if gone(&error) => return Ok(None),
        Err(error) => return Err(TryLockError::Error(error)),
    };
    folder.try_lock()?;
    let id = |meta: fs::Metadata| (meta.dev(), meta.ino());
    let locked = folder.metadata().map(id).map_err(TryLockError::Error)?;
    match fs::symlink_metadata(path).map(id) {
        Ok(current) if current == locked => Ok(Some(folder)),
        Ok(_) => Ok(None),
        Err(error) if gone(&error) => Ok(None),
        Err(error) => Err(TryLockError::Error(error)),
    }
}
