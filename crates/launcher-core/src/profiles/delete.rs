//! Deletes a profile with everything bmac keeps for it on the disk: its folder in each of [`PROFILE_FOLDERS`], so its
//! worlds, packs, game options, Xbox sign-in, logs and cache. There is no undo.
//!
//! The profile leaves the profiles file first. Only then are its folders renamed into a new
//! `<data dir>/.deleted-profile-<n>/`, and removed there. So a profile that is listed has all of its data at every
//! moment, and a bmac killed at any point leaves one of these:
//!
//! - Before the file is written: the profile as it was, and maybe an empty `.deleted-profile-*` folder.
//! - Before all folders are renamed: no profile, and the rest of its folders in their places, as [`super::delete`]
//!   leaves them. No profile gets its id again, so none shows them, and nothing removes them.
//! - After that: no profile, and a `.deleted-profile-*` folder with what is left of the data, which the next
//!   [`delete_with_data`] of any id removes.
//!
//! When a folder cannot be renamed, those that were go back and then the profile does, so it is listed again only with
//! all of its data.
//!
//! The [`launch::Claim`] is held throughout: no game runs or starts meanwhile, and a duplicate, or another delete with
//! data, waits. The lock on the profiles is held until the folders are renamed, not while their files are removed.
//!
//! No link is followed. A link in the place of one of the folders, or of one they are in, is refused before anything
//! changes. The renames go by the open folders that were checked, and a link among the profile's files is removed as a
//! link.

#[cfg(test)]
mod tests;

use std::fmt;
use std::fs::{self, DirEntry};
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rustix::fs::{
    AtFlags, CWD, Dir, FileType, Mode, OFlags, RenameFlags, chmodat, mkdirat, openat,
    renameat_with, statat,
};
use rustix::io::Errno;
use rustix::path::Arg;

use super::{Lock, ProfileError, list, load, save, unlist};
use crate::launch::{self, LaunchError};
use crate::paths::PROFILE_FOLDERS;

/// How the name of the folder in the data folder that deleted profiles' folders go to starts. A number follows.
const DELETED_PREFIX: &str = ".deleted-profile-";

const NOREPLACE: RenameFlags = RenameFlags::NOREPLACE;

/// A point a delete has reached, where a test can look at what a kill would leave, or get in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The folder the profile's folders go to exists, and the profile is still listed.
    Ready,
    /// The profile is no longer listed, and all of its folders are in their places.
    Unlisted,
    /// One more folder is out of its place.
    Moved,
    /// All are, the profiles can change again, and no file is removed yet.
    Unlocked,
}

/// Deletes the profile `id` and everything bmac keeps for it on the disk. The last profile is never deleted, and keeps
/// its data. Refused while a game runs, whichever profile's.
///
/// Also removes what an earlier call that was cut short left, even when `id` is refused, so running the same delete
/// again finishes it.
pub fn delete_with_data(data_dir: &Path, id: &str) -> Result<(), DeleteDataError> {
    delete_with(data_dir, id, &mut |_| {})
}

/// [`delete_with_data`], calling `reached` at each [`Step`].
fn delete_with(
    data_dir: &Path,
    id: &str,
    reached: &mut dyn FnMut(Step),
) -> Result<(), DeleteDataError> {
    // Makes the data folder, which the claim needs, and refuses one that is a link.
    list(data_dir)?;
    let _claim = launch::claim(data_dir).map_err(DeleteDataError::Claim)?;
    remove_leftovers(data_dir);
    let Some(deleted) = take_out(data_dir, id, reached)? else {
        return Ok(());
    };
    reached(Step::Unlocked);
    remove(&deleted).map_err(DeleteDataError::Leftover)
}

/// Takes the profile `id` out of the profiles file and its folders out of their places. The folder they are in now, or
/// `None` when the profile had none.
fn take_out(
    data_dir: &Path,
    id: &str,
    reached: &mut dyn FnMut(Step),
) -> Result<Option<PathBuf>, DeleteDataError> {
    let _lock = Lock::take(data_dir)?;
    let (before, _) = load(data_dir)?;
    let mut after = before.clone();
    unlist(&mut after, id)?;

    let data = open_folder(CWD, data_dir).map_err(move_error)?;
    let folders = folders_of(&data, id)?;
    if folders.is_empty() {
        save(data_dir, &after)?;
        return Ok(None);
    }
    let (path, deleted) = new_deleted_folder(data_dir, &data).map_err(move_error)?;
    reached(Step::Ready);
    if let Err(error) = save(data_dir, &after) {
        let _ = fs::remove_dir(&path);
        return Err(error.into());
    }
    reached(Step::Unlisted);

    let mut moved = Vec::with_capacity(folders.len());
    for folder in &folders {
        match renameat_with(&folder.parent, id, &deleted, folder.name, NOREPLACE) {
            Ok(()) => moved.push(folder),
            Err(Errno::NOENT) => continue,
            Err(errno) => {
                for folder in moved.iter().rev() {
                    renameat_with(&deleted, folder.name, &folder.parent, id, NOREPLACE)
                        .map_err(|errno| DeleteDataError::NotMoved(errno.into()))?;
                }
                save(data_dir, &before).map_err(|_| DeleteDataError::NotMoved(errno.into()))?;
                let _ = fs::remove_dir(&path);
                return Err(move_error(errno));
            }
        }
        reached(Step::Moved);
    }
    Ok(Some(path))
}

/// A profile's folder in one of [`PROFILE_FOLDERS`].
struct ProfileFolder {
    /// The one of [`PROFILE_FOLDERS`] it is in.
    name: &'static str,
    parent: OwnedFd,
}

/// The folders there are of the profile `id` in the open data folder `data`. A link in the place of one, or of one of
/// [`PROFILE_FOLDERS`], is an error.
fn folders_of(data: &OwnedFd, id: &str) -> Result<Vec<ProfileFolder>, DeleteDataError> {
    let mut found = Vec::with_capacity(PROFILE_FOLDERS.len());
    for name in PROFILE_FOLDERS {
        if !exists_unlinked(data, name, name)? {
            continue;
        }
        let parent = open_folder(data, name).map_err(move_error)?;
        if exists_unlinked(&parent, id, &format!("{name}/{id}"))? {
            found.push(ProfileFolder { name, parent });
        }
    }
    Ok(found)
}

/// Opens the folder `name` in the open folder `parent` to read. Fails on a link to one.
fn open_folder(parent: impl AsFd, name: impl Arg) -> Result<OwnedFd, Errno> {
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    openat(parent, name, flags, Mode::empty())
}

/// Whether `name` is in the open folder `parent`. A link there is an error that names it `label`.
fn exists_unlinked(parent: impl AsFd, name: &str, label: &str) -> Result<bool, DeleteDataError> {
    match statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(found) if FileType::from_raw_mode(found.st_mode) == FileType::Symlink => {
            Err(DeleteDataError::LinkedFolder {
                folder: label.to_owned(),
            })
        }
        Ok(_) => Ok(true),
        Err(Errno::NOENT) => Ok(false),
        Err(errno) => Err(move_error(errno)),
    }
}

fn deleted_name(number: u64) -> String {
    format!("{DELETED_PREFIX}{number}")
}

/// Makes an empty folder in the data folder for a profile's folders to go to. Hold the [`launch::Claim`] until it is
/// gone, so that no other delete takes it for a leftover.
fn new_deleted_folder(data_dir: &Path, data: &OwnedFd) -> Result<(PathBuf, OwnedFd), Errno> {
    let mut number = 1u64;
    loop {
        let name = deleted_name(number);
        match mkdirat(data, &name, Mode::RWXU) {
            Ok(()) => {
                let folder = open_folder(data, &name)?;
                return Ok((data_dir.join(name), folder));
            }
            Err(Errno::EXIST) => number += 1,
            Err(errno) => return Err(errno),
        }
    }
}

/// Removes what earlier deletes left. Hold the [`launch::Claim`], under which such a folder is no running delete's.
/// Best effort: one that cannot be removed is left.
fn remove_leftovers(data_dir: &Path) {
    let Ok(entries) = fs::read_dir(data_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if is_leftover(&entry) {
            let _ = remove(&entry.path());
        }
    }
}

/// Whether `entry` of the data folder is a folder [`new_deleted_folder`] made: its name is one that gives, and it holds
/// nothing but what a delete puts there. Anything else is not bmac's to remove.
fn is_leftover(entry: &DirEntry) -> bool {
    let has_the_name = entry.file_name().to_str().is_some_and(|name| {
        name.strip_prefix(DELETED_PREFIX)
            .and_then(|number| number.parse::<u64>().ok())
            .is_some_and(|number| number >= 1 && deleted_name(number) == name)
    });
    has_the_name
        && entry.file_type().is_ok_and(|kind| kind.is_dir())
        && fs::read_dir(entry.path()).is_ok_and(|mut inside| {
            inside.all(|entry| {
                entry.is_ok_and(|entry| {
                    PROFILE_FOLDERS
                        .iter()
                        .any(|name| entry.file_name() == *name)
                })
            })
        })
}

/// Removes `folder` with all it holds, following no link. Files and folders locked in Finder are unlocked for it, and
/// folders whose permissions keep their owner from removing what is in them get those permissions.
///
/// A lock is on the file, not on its name: unlocking one with a hard link outside `folder` unlocks that other name too.
fn remove(folder: &Path) -> io::Result<()> {
    if fs::remove_dir_all(folder).is_ok() {
        return Ok(());
    }
    // A locked folder's permissions cannot change, and what is in a closed one cannot be unlocked, so each can uncover
    // more for the other to do.
    loop {
        unlock(folder);
        if !open_folder(CWD, folder).is_ok_and(|folder| allow_removal(&folder)) {
            break;
        }
    }
    fs::remove_dir_all(folder)
}

fn unlock(folder: &Path) {
    // The standard library cannot change file flags. `-P` leaves a link and what it points to as they are.
    let _ = Command::new("/usr/bin/chflags")
        .args(["-RP", "nouchg,nouappnd"])
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Gives the owner all permissions on each folder inside the open folder `folder`, at any depth, and says whether that
/// changed one. Files keep theirs, which do not matter for a removal and are shared with a hard link elsewhere.
fn allow_removal(folder: &OwnedFd) -> bool {
    let Ok(entries) = Dir::read_from(folder) else {
        return false;
    };
    // Read to the end first, so that a deep tree holds one open folder per level and not two.
    let names: Vec<_> = entries
        .flatten()
        .map(|entry| entry.file_name().to_owned())
        .collect();
    let mut changed = false;
    for name in names {
        // `..` leads out of the folder.
        if matches!(name.to_bytes(), b"." | b"..") {
            continue;
        }
        let Ok(found) = statat(folder, &name, AtFlags::SYMLINK_NOFOLLOW) else {
            continue;
        };
        if FileType::from_raw_mode(found.st_mode) != FileType::Directory {
            continue;
        }
        let mode = Mode::from_raw_mode(found.st_mode);
        if !mode.contains(Mode::RWXU) {
            let allowed = mode | Mode::RWXU;
            changed |= chmodat(folder, &name, allowed, AtFlags::SYMLINK_NOFOLLOW).is_ok();
        }
        if let Ok(inner) = open_folder(folder, &name) {
            changed |= allow_removal(&inner);
        }
    }
    changed
}

fn move_error(errno: Errno) -> DeleteDataError {
    DeleteDataError::Move(errno.into())
}

/// Why a profile was not deleted with its data, or not all of it. Holds no path but [`LinkedFolder`]'s, which is in the
/// data folder; a [`LaunchError`] may name one.
///
/// [`LinkedFolder`]: Self::LinkedFolder
#[derive(Debug)]
pub enum DeleteDataError {
    /// Nothing was deleted.
    Profiles(ProfileError),
    /// A game runs ([`LaunchError::Playing`]), or bmac could not tell. Nothing was deleted.
    Claim(LaunchError),
    /// One of the profile's folders, or a folder they are in, is a symbolic link. Nothing was deleted.
    LinkedFolder {
        /// Its path in the data folder.
        folder: String,
    },
    /// One of the profile's folders could not be looked at or renamed. Nothing was deleted.
    Move(io::Error),
    /// The profile is deleted, but some of its files are still on the disk. The next [`delete_with_data`] of any id
    /// removes them.
    Leftover(io::Error),
    /// The profile is deleted, but one of its folders could not be renamed, and the profile could not be put back.
    /// Nothing removes what is still in the place of its folders.
    NotMoved(io::Error),
}

impl fmt::Display for DeleteDataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profiles(error) => write!(f, "{error}"),
            Self::Claim(error) => write!(f, "{error}"),
            Self::LinkedFolder { folder } => write!(
                f,
                "the profile was not deleted: {folder:?} in the data folder is a symbolic link, and bmac deletes a \
                 profile's data only from a real folder"
            ),
            Self::Move(error) => write!(
                f,
                "the profile was not deleted, because its data cannot be moved: {error}"
            ),
            Self::Leftover(error) => write!(
                f,
                "the profile is deleted, but some of its files could not be: {error}; the next profile delete with \
                 data tries again"
            ),
            Self::NotMoved(error) => write!(
                f,
                "the profile is deleted, but some of its data is still on the disk, because it cannot be moved: \
                 {error}"
            ),
        }
    }
}

impl std::error::Error for DeleteDataError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(match self {
            Self::Profiles(error) => error,
            Self::Claim(error) => error,
            Self::Move(error) | Self::Leftover(error) | Self::NotMoved(error) => error,
            Self::LinkedFolder { .. } => return None,
        })
    }
}

impl From<ProfileError> for DeleteDataError {
    fn from(error: ProfileError) -> Self {
        Self::Profiles(error)
    }
}
