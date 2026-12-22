//! Adds a world or pack file to a profile's game data.
//!
//! The file is unpacked beside `games/` ([`archive`]), and what it holds is moved into place with one rename, so
//! the game folders gain a whole world or pack, or nothing. Every world import makes a new folder. A pack takes the
//! place of the profile's packs of its kind with its uuid ([`pack`]).
//!
//! An import is refused while the profile's game runs, checked before unpacking and again right before the rename.
//! Nothing keeps a game from starting between that second check and the rename: one that does sees the world or pack
//! whole or not at all.
//!
//! Missing folders down to the one for the item's kind are made. As in [`archive`], a link in the place of one is
//! refused, and a process of the same user that swaps one in after the check is not guarded against.

mod pack;
#[cfg(test)]
mod tests;

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

use super::archive::{self, Limits};
use super::{ContentError, ItemKind, LEVEL_DAT_FILE};
use crate::launch::{self, LaunchError, RUNNING_FILE};

/// The extension of a world file, in any case.
const WORLD_EXTENSION: &str = "mcworld";

/// The extension of a pack file, in any case.
const PACK_EXTENSION: &str = "mcpack";

const NEW_ID_CHARS: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

const NEW_ID_LEN: usize = 12;

/// What an import added to the profile, in the order it was added. Holds no path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    added: Vec<Added>,
}

impl Imported {
    pub fn added(&self) -> &[Added] {
        &self.added
    }
}

/// One world or pack an import added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    kind: ItemKind,
    id: String,
    name: String,
}

impl Added {
    pub fn kind(&self) -> ItemKind {
        self.kind
    }

    /// The item's folder name, as the listing for its kind gives it.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The name the listing shows for it.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Adds the `.mcworld` or `.mcpack` file `file` to the profile `profile_id`: a world as a new world, a pack in place
/// of any the profile has with its uuid. The file's `level.dat` or `manifest.json` is at its root, or in the only
/// folder there; files beside that folder are left out.
pub fn import(data_dir: &Path, profile_id: &str, file: &Path) -> Result<Imported, ContentError> {
    import_with(data_dir, profile_id, file, &mut |_| {})
}

/// A point an import has reached, where a test can look at what a kill would leave, or get in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The file is unpacked, and the second look for a running game is still to come.
    Unpacked,
    /// A rename into or out of the profile's pack folder is done.
    PackMoved,
}

/// [`import`], calling `reached` at each [`Step`].
fn import_with(
    data_dir: &Path,
    profile_id: &str,
    file: &Path,
    reached: &mut dyn FnMut(Step),
) -> Result<Imported, ContentError> {
    super::known_profile(data_dir, profile_id)?;
    let is_pack = has_extension(file, PACK_EXTENSION);
    if !is_pack && !has_extension(file, WORLD_EXTENSION) {
        return Err(ContentError::NotContent);
    }
    refuse_while_playing(data_dir, profile_id)?;
    let archive = archive::unpack(data_dir, profile_id, file, &Limits::default())?;
    reached(Step::Unpacked);
    let added = if is_pack {
        pack::check(archive.path())?.add(data_dir, profile_id, reached)?
    } else {
        add_world(data_dir, profile_id, archive.path())?
    };
    Ok(Imported { added: vec![added] })
}

fn has_extension(file: &Path, wanted: &str) -> bool {
    file.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
}

/// Moves the world in the unpacked archive at `unpacked` into the profile's worlds folder.
fn add_world(data_dir: &Path, profile_id: &str, unpacked: &Path) -> Result<Added, ContentError> {
    let world = root_with(unpacked, LEVEL_DAT_FILE)?;
    let worlds = super::make_content_folder(data_dir, profile_id, ItemKind::World.folder())?;
    refuse_while_playing(data_dir, profile_id)?;
    let id = move_to_new_id(&world, &worlds, new_id).map_err(ContentError::Write)?;
    let world = super::world(&worlds.join(&id), id);
    Ok(Added {
        kind: ItemKind::World,
        id: world.id,
        name: world.name,
    })
}

/// The folder holding the regular file `marker`: `unpacked` itself, or the only folder in it.
fn root_with(unpacked: &Path, marker: &str) -> Result<PathBuf, ContentError> {
    let holds_marker = |folder: &Path| super::regular(&folder.join(marker)).is_some();
    if holds_marker(unpacked) {
        return Ok(unpacked.to_path_buf());
    }
    let mut folders = Vec::new();
    for entry in fs::read_dir(unpacked).map_err(ContentError::Read)? {
        let entry = entry.map_err(ContentError::Read)?;
        if entry.file_type().map_err(ContentError::Read)?.is_dir() {
            folders.push(entry.path());
        }
    }
    match <[PathBuf; 1]>::try_from(folders) {
        Ok([folder]) if holds_marker(&folder) => Ok(folder),
        _ => Err(ContentError::NotContent),
    }
}

/// Renames `folder` into `parent` under the first of `ids` that nothing there has, and returns that id.
fn move_to_new_id(
    folder: &Path,
    parent: &Path,
    mut ids: impl FnMut() -> io::Result<String>,
) -> io::Result<String> {
    loop {
        let id = ids()?;
        // A plain rename would replace an empty folder.
        match renameat_with(CWD, folder, CWD, parent.join(&id), RenameFlags::NOREPLACE) {
            Ok(()) => return Ok(id),
            Err(Errno::EXIST) => {}
            Err(errno) => return Err(errno.into()),
        }
    }
}

/// [`NEW_ID_LEN`] random characters from [`NEW_ID_CHARS`].
fn new_id() -> io::Result<String> {
    let chars = NEW_ID_CHARS.len();
    // Bytes past the last whole multiple of the alphabet would make its first characters likelier.
    let usable = 256 / chars * chars;
    let mut random = File::open("/dev/urandom")?;
    let mut bytes = [0; NEW_ID_LEN];
    let mut id = String::with_capacity(NEW_ID_LEN);
    while id.len() < NEW_ID_LEN {
        random.read_exact(&mut bytes)?;
        let picked = bytes
            .iter()
            .map(|&byte| usize::from(byte))
            .filter(|&byte| byte < usable)
            .map(|byte| char::from(NEW_ID_CHARS[byte % chars]));
        id.extend(picked.take(NEW_ID_LEN - id.len()));
    }
    Ok(id)
}

/// Refuses with [`ContentError::Playing`] while the profile's own game runs. Another profile's game reads none of
/// this profile's folders.
pub(super) fn refuse_while_playing(data_dir: &Path, profile_id: &str) -> Result<(), ContentError> {
    match launch::running(data_dir) {
        Ok(Some(game)) if game.profile() == profile_id => Err(ContentError::Playing),
        Ok(_) => Ok(()),
        Err(error) => Err(ContentError::GameCheck(check_failure(error))),
    }
}

/// Why the look for a running game failed, without the path a [`LaunchError`] may show.
fn check_failure(error: LaunchError) -> String {
    match error {
        LaunchError::ProcessCheck(error) | LaunchError::Write { source: error, .. } => {
            error.to_string()
        }
        LaunchError::LinkedRunningRecord(_) => {
            "the data folder, the running game's record or its lock is a symbolic link".to_owned()
        }
        LaunchError::BadRunningRecord { reason, .. } => {
            format!("{RUNNING_FILE} is not readable: {reason}; delete it once no game is running")
        }
        _ => "the running game's record could not be checked".to_owned(),
    }
}
