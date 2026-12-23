//! Deletes one world or pack from a profile's game data. There is no undo.
//!
//! The item's folder is renamed to `<data dir>/profile-data/<profile id>/.delete-<random>/item`, outside `games/`, and
//! removed there. So a bmac killed at any point leaves the item whole in the game's folder or gone from it, and what
//! is left of `.delete-*` is removed by the next delete or import for the profile ([`archive`]).
//!
//! What is renamed is the folder that was checked, not whatever its path leads to by then:
//!
//! - Every folder from the data folder down to the item is opened from the one above it without following a link, and
//!   the rename goes by those open folders. A link put in the place of one after a check is refused, not followed.
//! - The item is opened before the rename and compared with what the rename moved. Anything else goes back, and
//!   nothing is removed.
//! - The folder the item is in is locked meanwhile, as an import locks the one it changes packs in, so neither takes a
//!   pack from under the other.
//!
//! A delete is refused while the profile's game runs, checked right before the rename. As for an import, nothing keeps
//! a game from starting in between: one that does sees the item whole or not at all.

#[cfg(test)]
mod tests;

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;

use rustix::fs::{
    AtFlags, CWD, Dir, FileType, Mode, OFlags, RenameFlags, fstat, openat, renameat_with, statat,
};
use rustix::io::Errno;

use super::import::refuse_while_playing_now;
use super::{ContentError, ItemKind, archive, content_steps, item_folder};
use crate::paths;

/// The item's name in its `.delete-*` folder.
const ITEM: &str = "item";

/// Opens a folder to read, and fails on a link to one.
const FOLDER: OFlags = OFlags::DIRECTORY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// A point a delete has reached, where a test can look at what a kill would leave, or get in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The id is checked by path; no folder is open.
    Checked,
    /// The item is open and the folder it is in locked. The look for a running game is still to come.
    Opened,
    /// The item is out of the game's folder, and not yet compared with the one that was opened.
    Moved,
}

/// Deletes the `kind` item `id` of the profile `profile_id`. An id [`item_folder`] refuses is
/// [`ContentError::UnknownItem`], as is one that differs from the folder's name only in a way the volume overlooks,
/// such as case.
///
/// Succeeds once the item is out of the game's folder. Removing its files is best effort, as for any `.delete-*`
/// folder: what cannot be removed is tried again by the next delete or import.
pub fn delete(
    data_dir: &Path,
    profile_id: &str,
    kind: ItemKind,
    id: &str,
) -> Result<(), ContentError> {
    delete_with(data_dir, profile_id, kind, id, &mut |_| {})
}

/// [`delete`], calling `reached` at each [`Step`].
fn delete_with(
    data_dir: &Path,
    profile_id: &str,
    kind: ItemKind,
    id: &str,
    reached: &mut dyn FnMut(Step),
) -> Result<(), ContentError> {
    item_folder(data_dir, profile_id, kind, id)?;
    let unknown = || ContentError::UnknownItem {
        kind,
        id: id.to_owned(),
    };
    archive::remove_leftovers(&paths::profile_data_dir(data_dir, profile_id));
    // Locals drop in reverse, so the item's files are removed after `parent` and its lock are released.
    let temp = archive::delete_folder(data_dir, profile_id).map_err(ContentError::Write)?;
    reached(Step::Checked);

    let (profile, parent) = open_folders(data_dir, profile_id, kind)?.ok_or_else(unknown)?;
    let temp_name = temp.path().file_name().unwrap_or_default();
    let out = openat(&profile, temp_name, FOLDER, Mode::empty()).map_err(write_error)?;
    parent.lock().map_err(ContentError::Write)?;
    if !lists(&parent, id).map_err(read_error)? {
        return Err(unknown());
    }
    let item = match openat(&parent, id, FOLDER, Mode::empty()) {
        Ok(item) => item,
        Err(Errno::NOENT | Errno::NOTDIR | Errno::LOOP) => return Err(unknown()),
        Err(errno) => return Err(read_error(errno)),
    };
    reached(Step::Opened);

    refuse_while_playing_now(data_dir, profile_id)?;
    match renameat_with(&parent, id, &out, ITEM, RenameFlags::NOREPLACE) {
        Ok(()) => {}
        Err(Errno::NOENT) => return Err(unknown()),
        Err(errno) => return Err(write_error(errno)),
    }
    reached(Step::Moved);
    if is_at(&item, &out, ITEM) {
        return Ok(());
    }
    put_back(&out, &parent, id).map_err(|errno| {
        // Neither the end of this delete nor a later clean-up may remove it, so its folder gets a name they pass over.
        let mut kept = OsString::from("kept");
        kept.push(temp_name);
        let _ = renameat_with(&profile, temp_name, &profile, &kept, RenameFlags::NOREPLACE);
        write_error(errno)
    })?;
    Err(unknown())
}

/// The profile's folder and the one its items of `kind` are in, each opened from the folder above it. `None` when one
/// on the way does not exist. A link is [`ContentError::LinkedFolder`], as in [`item_folder`].
fn open_folders(
    data_dir: &Path,
    profile_id: &str,
    kind: ItemKind,
) -> Result<Option<(OwnedFd, File)>, ContentError> {
    let mut folder = openat(CWD, data_dir, FOLDER, Mode::empty()).map_err(read_error)?;
    let mut above_games = None;
    for (step, label) in content_steps(data_dir, profile_id, kind.folder()).1 {
        let name = step.file_name().unwrap_or_default();
        let next = match openat(&folder, name, FOLDER, Mode::empty()) {
            Ok(next) => next,
            Err(Errno::NOENT) => return Ok(None),
            Err(_) if is_link(&folder, name) => {
                return Err(ContentError::LinkedFolder { folder: label });
            }
            Err(errno) => return Err(read_error(errno)),
        };
        let above = std::mem::replace(&mut folder, next);
        if label == "games" {
            above_games = Some(above);
        }
    }
    Ok(above_games.map(|profile| (profile, File::from(folder))))
}

/// Whether `name` in `folder` is a symbolic link. Opening one as a folder gives the error a file gives.
fn is_link(folder: impl AsFd, name: &OsStr) -> bool {
    statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)
        .is_ok_and(|found| FileType::from_raw_mode(found.st_mode) == FileType::Symlink)
}

/// Whether `folder` has an entry whose name is `id` to the byte.
fn lists(folder: impl AsFd, id: &str) -> Result<bool, Errno> {
    for entry in Dir::read_from(folder)? {
        if entry?.file_name().to_bytes() == id.as_bytes() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `name` in `folder` is the open folder `item`.
fn is_at(item: impl AsFd, folder: impl AsFd, name: &str) -> bool {
    match (fstat(item), statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)) {
        (Ok(item), Ok(found)) => (item.st_dev, item.st_ino) == (found.st_dev, found.st_ino),
        _ => false,
    }
}

/// Moves what was taken from `parent` back from `out`, under the name `id`, or with `-2` or the next free number after
/// it when something has that name by now.
fn put_back(out: impl AsFd, parent: impl AsFd, id: &str) -> Result<(), Errno> {
    let mut number = 1;
    loop {
        let name = match number {
            1 => id.to_owned(),
            _ => format!("{id}-{number}"),
        };
        match renameat_with(&out, ITEM, &parent, &name, RenameFlags::NOREPLACE) {
            Err(Errno::EXIST) => number += 1,
            result => return result,
        }
    }
}

fn read_error(errno: Errno) -> ContentError {
    ContentError::Read(io::Error::from(errno))
}

fn write_error(errno: Errno) -> ContentError {
    ContentError::Write(io::Error::from(errno))
}
