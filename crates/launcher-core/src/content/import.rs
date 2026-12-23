//! Adds what a world, pack or add-on file holds to a profile's game data.
//!
//! The file is unpacked beside `games/` ([`archive`]), and each world or pack in it is moved into place with one
//! rename, so the game folders gain a whole one or nothing. Every world import makes a new folder. A pack takes the
//! place of the profile's packs of its kind with its uuid ([`pack`]). An add-on can hold several worlds and packs
//! ([`addon`]).
//!
//! All of a file's items are added or none. Everything is unpacked and checked before the first rename. An error
//! after it, a full disk say, moves back what was moved, the last item first. Two things can still leave the profile
//! with some of the items:
//!
//! - bmac is killed between two renames. The items up to there stay added.
//! - Moving an item back fails as well. That item stays added; the others are still moved back.
//!
//! Either way each world and pack is whole, no world the profile had is touched, and of each pack the profile has the
//! old one or the new one, as [`pack`] says. Importing the file again adds the rest, and its worlds once more.
//!
//! An import is refused while the profile's game runs, checked before unpacking and again right before the first
//! rename. Nothing keeps a game from starting between that second check and the renames: one that does sees each world
//! or pack whole or not at all.
//!
//! An import that overlaps a delete of its profile is over before the delete, or is refused as one for an unknown
//! profile. It holds the lock on the profiles, which a delete needs, in two short steps, and looks for the profile first
//! in each: making its temp folder, and moving the items into place. It holds none while it unpacks, so a delete can
//! take the profile's folder away then. The unpacking then fails, as it makes no folder anew.
//!
//! Missing folders down to the one for each item's kind are made. As in [`archive`], a link in the place of one is
//! refused, and a process of the same user that swaps one in after the check is not guarded against.

mod addon;
mod pack;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fs::{self, File};
use std::io::{self, Read};
use std::mem;
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, RenameFlags, renameat_with};

use self::pack::{Installed, NewPack};
use super::archive::{self, Limits};
use super::{ContentError, ItemKind, LEVEL_DAT_FILE};
use crate::launch::{self, LaunchError, RUNNING_FILE, RunningGame};
use crate::paths;

/// The extension of a world file, in any case.
const WORLD_EXTENSION: &str = "mcworld";

/// The extension of a pack file, in any case.
const PACK_EXTENSION: &str = "mcpack";

/// The extension of an add-on file, in any case.
const ADDON_EXTENSION: &str = "mcaddon";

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

/// Adds the `.mcworld`, `.mcpack` or `.mcaddon` file `file` to the profile `profile_id`: a world as a new world, a
/// pack in place of any the profile has with its uuid, and each world and pack in an add-on, in the order of their
/// names there. A world's `level.dat` or a pack's `manifest.json` is at its file's root, or in the only folder there;
/// files beside that folder are left out. An add-on's packs and worlds are found in the same two places.
pub fn import(data_dir: &Path, profile_id: &str, file: &Path) -> Result<Imported, ContentError> {
    import_with(data_dir, profile_id, file, &Limits::default(), &mut |_| {})
}

/// A point an import has reached, where a test can look at what a kill would leave, or get in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The file itself is being unpacked.
    Unpacking(archive::Step),
    /// Everything is unpacked and checked, and the second look for a running game is still to come.
    Unpacked,
    /// A rename into or out of one of the profile's game folders is done.
    Moved,
}

/// [`import`] within `limits`, calling `reached` at each [`Step`].
fn import_with(
    data_dir: &Path,
    profile_id: &str,
    file: &Path,
    limits: &Limits,
    reached: &mut dyn FnMut(Step),
) -> Result<Imported, ContentError> {
    super::known_profile(data_dir, profile_id)?;
    unpack_and_add(data_dir, profile_id, file, limits, reached).map_err(|error| {
        match super::known_profile(data_dir, profile_id) {
            Err(unknown @ ContentError::UnknownProfile { .. }) => {
                // A delete that keeps the data leaves the folder this import made. An empty one goes even when it was there
                // before the import, as it holds nothing to keep. One with anything in it stays.
                let _ = fs::remove_dir(paths::profile_data_dir(data_dir, profile_id));
                unknown
            }
            _ => error,
        }
    })
}

fn unpack_and_add(
    data_dir: &Path,
    profile_id: &str,
    file: &Path,
    limits: &Limits,
    reached: &mut dyn FnMut(Step),
) -> Result<Imported, ContentError> {
    let kind = FileKind::of(file).ok_or(ContentError::NotContent)?;
    refuse_while_playing(data_dir, profile_id)?;
    let mut unpacked = archive::unpack_with(data_dir, profile_id, file, limits, &mut |step| {
        reached(Step::Unpacking(step));
    })?;
    let temp = archive::temp_folder(data_dir, profile_id).map_err(ContentError::Write)?;
    let items = match kind {
        FileKind::World => vec![Item::world(unpacked.path())?],
        FileKind::Pack => vec![Item::Pack(pack::check(unpacked.path())?)],
        FileKind::AddOn => addon::items(&mut unpacked, temp.path(), limits)?,
    };
    reached(Step::Unpacked);
    let added = add(data_dir, profile_id, items, temp.path(), reached)?;
    Ok(Imported { added })
}

/// What a file to import is, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileKind {
    World,
    Pack,
    AddOn,
}

impl FileKind {
    fn of(file: &Path) -> Option<Self> {
        let extension = file.extension()?;
        [
            (WORLD_EXTENSION, Self::World),
            (PACK_EXTENSION, Self::Pack),
            (ADDON_EXTENSION, Self::AddOn),
        ]
        .into_iter()
        .find_map(|(wanted, kind)| extension.eq_ignore_ascii_case(wanted).then_some(kind))
    }
}

/// A world or pack that can be added, still where it was unpacked.
#[derive(Debug)]
enum Item {
    /// The world in this folder.
    World(PathBuf),
    Pack(NewPack),
}

impl Item {
    /// Finds the world in the unpacked archive at `unpacked`. Changes nothing.
    fn world(unpacked: &Path) -> Result<Self, ContentError> {
        root_with(unpacked, LEVEL_DAT_FILE).map(Self::World)
    }

    fn kind(&self) -> ItemKind {
        match self {
            Self::World(_) => ItemKind::World,
            Self::Pack(pack) => pack.kind().into(),
        }
    }

    fn folder(&self) -> &Path {
        match self {
            Self::World(folder) => folder,
            Self::Pack(pack) => pack.folder(),
        }
    }
}

/// An item about to be moved into place.
struct Ready {
    item: Item,
    /// The game folder for its kind.
    parent: PathBuf,
    /// A temp folder of its own, which holds the item as `new`.
    temp: PathBuf,
}

impl Ready {
    fn waiting(&self) -> PathBuf {
        self.temp.join("new")
    }
}

/// Moves `items` into the profile's folders for their kinds, and the packs they replace into the temp folder `temp`.
/// On an error, moves everything back as far as that works. The profile is not deleted meanwhile.
fn add(
    data_dir: &Path,
    profile_id: &str,
    items: Vec<Item>,
    temp: &Path,
    reached: &mut dyn FnMut(Step),
) -> Result<Vec<Added>, ContentError> {
    let _profiles = super::lock_known_profile(data_dir, profile_id)?;
    let mut ready = Vec::with_capacity(items.len());
    for (n, item) in items.into_iter().enumerate() {
        let parent = super::make_content_folder(data_dir, profile_id, item.kind().folder())?;
        let temp = temp.join(format!("item-{n}"));
        fs::create_dir(&temp).map_err(ContentError::Write)?;
        let ready_item = Ready { item, parent, temp };
        // The item can be the unpacked archive's own temp folder. A pack trading places from there would leave the
        // old pack in that folder's place without its lock, which stays with the folder it was taken on.
        fs::rename(ready_item.item.folder(), ready_item.waiting()).map_err(ContentError::Write)?;
        ready.push(ready_item);
    }

    let pack_folders = ready
        .iter()
        .filter(|ready| matches!(ready.item, Item::Pack(_)))
        .map(|ready| &*ready.parent);
    let _locks = pack::lock(pack_folders)?;
    let mut installed: HashMap<&Path, Installed> = HashMap::new();
    let mut replaced = Vec::with_capacity(ready.len());
    for Ready { item, parent, .. } in &ready {
        replaced.push(match item {
            Item::World(_) => Vec::new(),
            Item::Pack(pack) => {
                let installed = match installed.entry(parent) {
                    Entry::Occupied(read) => read.into_mut(),
                    Entry::Vacant(unread) => unread.insert(Installed::read(parent)?),
                };
                installed.take_replaced_by(pack)
            }
        });
    }
    refuse_while_playing_now(data_dir, profile_id)?;

    let mut moves = Moves::new(reached);
    let ids: io::Result<Vec<String>> = ready
        .iter()
        .zip(replaced)
        .enumerate()
        .map(|(n, (ready, replaced))| {
            moves.item = n;
            let (waiting, parent) = (ready.waiting(), &ready.parent);
            match &ready.item {
                Item::World(_) => move_to_new_id(&waiting, parent, new_id, &mut moves),
                Item::Pack(pack) => pack::swap(
                    &waiting,
                    parent,
                    pack.uuid(),
                    replaced,
                    &ready.temp,
                    &mut moves,
                ),
            }
        })
        .collect();
    let ids = ids.map_err(|error| {
        moves.undo();
        ContentError::Write(error)
    })?;
    let added = ready.iter().zip(ids).map(|(ready, id)| {
        let folder = ready.parent.join(&id);
        let (id, name) = match &ready.item {
            Item::World(_) => {
                let world = super::world(&folder, id);
                (world.id, world.name)
            }
            Item::Pack(new) => {
                let pack = super::pack(&folder, new.kind(), id);
                (pack.id, pack.name)
            }
        };
        Added {
            kind: ready.item.kind(),
            id,
            name,
        }
    });
    Ok(added.collect())
}

/// The renames an import has done in the game folders, kept so that they can be taken back.
struct Moves<'a> {
    /// The number of the item being moved.
    item: usize,
    done: Vec<Move>,
    /// Called after every rename, those that take one back included.
    reached: &'a mut dyn FnMut(Step),
}

struct Move {
    item: usize,
    from: PathBuf,
    to: PathBuf,
    how: RenameFlags,
}

impl<'a> Moves<'a> {
    fn new(reached: &'a mut dyn FnMut(Step)) -> Self {
        Self {
            item: 0,
            done: Vec::new(),
            reached,
        }
    }

    /// Renames `from` to `to`. `how` is `NOREPLACE` or `EXCHANGE`, so nothing is ever lost to a rename.
    fn rename(&mut self, from: &Path, to: &Path, how: RenameFlags) -> io::Result<()> {
        renameat_with(CWD, from, CWD, to, how)?;
        self.done.push(Move {
            item: self.item,
            from: from.to_path_buf(),
            to: to.to_path_buf(),
            how,
        });
        (self.reached)(Step::Moved);
        Ok(())
    }

    /// Takes the renames back, last first. Where one cannot be, the item's earlier ones stand: a new pack leaves only
    /// once every pack it replaced is back.
    fn undo(&mut self) {
        let mut stuck = None;
        for Move {
            item,
            from,
            to,
            how,
        } in mem::take(&mut self.done).into_iter().rev()
        {
            if stuck == Some(item) {
                continue;
            }
            match renameat_with(CWD, &to, CWD, &from, how) {
                Ok(()) => (self.reached)(Step::Moved),
                Err(_) => stuck = Some(item),
            }
        }
    }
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
    moves: &mut Moves,
) -> io::Result<String> {
    loop {
        let id = ids()?;
        // A plain rename would replace an empty folder.
        match moves.rename(folder, &parent.join(&id), RenameFlags::NOREPLACE) {
            Ok(()) => return Ok(id),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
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
fn refuse_while_playing(data_dir: &Path, profile_id: &str) -> Result<(), ContentError> {
    refuse_if_playing(launch::running(data_dir), profile_id)
}

/// [`refuse_while_playing`] that never waits for a [`launch::Claim`]. A profile's delete holds the claim while it waits
/// for the lock on the profiles, so a caller that has that lock, or a pack folder's, may not wait for the claim.
pub(super) fn refuse_while_playing_now(
    data_dir: &Path,
    profile_id: &str,
) -> Result<(), ContentError> {
    refuse_if_playing(launch::running_now(data_dir), profile_id)
}

fn refuse_if_playing(
    running: Result<Option<RunningGame>, LaunchError>,
    profile_id: &str,
) -> Result<(), ContentError> {
    match running {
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
