//! What a profile's game data folder holds: its worlds and its packs.
//!
//! The game data folder is `<data dir>/profile-data/<profile id>/games/com.mojang/` ([`paths::profile_data_dir`]
//! plus `games/com.mojang`; the profile folder is the one a launch passes as `-dd`).
//!
//! [`worlds`] lists the folders under its `minecraftWorlds/`, one [`World`] each, newest played first.
//! "Played" is `level.dat`'s modification time. The game rewrites that file on every save, so its time follows
//! play closely; the exact `LastPlayed` value lives inside it as NBT, which bmac does not parse.
//!
//! [`packs`] lists the folders under its `resource_packs/` and `behavior_packs/`, one [`Pack`] each, by name. A
//! pack's name, uuid and version come from its `manifest.json` ([`manifest`]).
//!
//! A world's name is the first line of its `levelname.txt`; a pack's is its manifest's `header.name`, or the
//! `texts/en_US.lang` value that name is the key of. Any world or pack author writes those files and the name
//! reaches the UI, so it is cleaned ([`clean_name`]), and a file that is missing, a link, unreadable, or gives a
//! name that cleans to nothing gives way to the folder name.
//!
//! [`icon`] reads one world's or pack's picture, by its id ([`item_folder`] checks the id).
//!
//! Entries whose name starts with `.`, holds a control character or is not UTF-8 are skipped, as are files.
//! Nothing here follows a symbolic link: a linked folder on the way to the worlds or packs is an error, and a
//! linked world or pack folder, or a linked file in one, counts as absent. Listing and icons write nothing, so a
//! profile that has never run lists nothing rather than gaining folders.
//!
//! [`archive`] unpacks a world or pack file into a temp folder beside `games/`, and [`import()`] moves the world or
//! pack from there into the folder for its kind. [`delete()`] moves one out beside `games/` and removes it there.
//! [`copy`] copies all of them, with the game options, for [`profiles::duplicate()`].

pub mod archive;
pub(crate) mod copy;
mod delete;
#[cfg(any(test, feature = "fixtures"))]
#[doc(hidden)]
pub mod fixture;
mod import;
pub mod manifest;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rustix::fs::OFlags;
use serde::Serialize;

use self::archive::ArchiveError;
pub use self::copy::CopyError;
pub use self::delete::delete;
pub use self::import::{Added, Imported, import};
use self::manifest::Manifest;
use crate::paths;
use crate::profiles::{self, PROFILES_FILE, ProfileError};

/// The folders from a profile's folder down to its game data folder.
const GAME_DATA_PATH: [&str; 2] = ["games", "com.mojang"];

/// Under the game data folder: one folder per world.
const WORLDS_FOLDER: &str = "minecraftWorlds";

/// Under a world folder: the world's name, on its first line.
const LEVEL_NAME_FILE: &str = "levelname.txt";

/// Under a world folder: the world's state, rewritten on every save.
const LEVEL_DAT_FILE: &str = "level.dat";

/// Under a world folder: its preview picture. Often absent.
const ICON_FILE: &str = "world_icon.jpeg";

/// The most of `levelname.txt` read, in bytes.
const NAME_READ_MAX: usize = 4096;

/// Under a pack folder: what the pack is.
const MANIFEST_FILE: &str = "manifest.json";

/// Under a pack folder: its picture. Often absent.
const PACK_ICON_FILE: &str = "pack_icon.png";

/// The most of `manifest.json` read, in bytes. Real manifests are a few KiB.
const MANIFEST_READ_MAX: usize = 1024 * 1024;

/// The most of `texts/en_US.lang` read, in bytes. A pack's own texts are rarely more than a few KiB.
const LANG_READ_MAX: usize = 256 * 1024;

/// The largest icon returned, in bytes. A game-made world icon is an 800x450 JPEG of a few KiB and pack icons are
/// small PNGs; the cap keeps a hostile pack from sending megabytes through the app's IPC.
pub const ICON_READ_MAX: u64 = 2 * 1024 * 1024;

/// How a JPEG file starts: the start-of-image marker and the first byte of the next marker.
const JPEG_START: [u8; 3] = [0xFF, 0xD8, 0xFF];

/// How a PNG file starts.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

/// The longest name, in characters, after cleaning.
pub const WORLD_NAME_MAX_CHARS: usize = 100;

/// Starts a formatting code, which the character after it completes.
const FORMAT_MARK: char = '§';

/// One world. Holds no path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct World {
    id: String,
    name: String,
    last_played: Option<i64>,
    has_icon: bool,
}

impl World {
    /// The world's folder name, the game's own id for it.
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// `level.dat`'s modification time in Unix seconds, or `None` without one.
    pub fn last_played(&self) -> Option<i64> {
        self.last_played
    }

    /// Whether `world_icon.jpeg` is a regular file.
    pub fn has_icon(&self) -> bool {
        self.has_icon
    }
}

/// Which of the game data folder's pack folders a pack is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackKind {
    /// In `resource_packs/`: textures, sounds, models and UI.
    ResourcePack,
    /// In `behavior_packs/`: game rules for entities, items, blocks and scripts.
    BehaviorPack,
}

impl PackKind {
    /// The kind as JSON writes it: `resource_pack` or `behavior_pack`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ResourcePack => "resource_pack",
            Self::BehaviorPack => "behavior_pack",
        }
    }

    /// The folder in the game data folder that holds packs of this kind.
    const fn folder(self) -> &'static str {
        match self {
            Self::ResourcePack => "resource_packs",
            Self::BehaviorPack => "behavior_packs",
        }
    }
}

/// What a single world or pack is, as an id names one within its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    World,
    ResourcePack,
    BehaviorPack,
}

impl ItemKind {
    /// The kind `text` names: `world`, or a pack kind as [`PackKind::as_str`] writes it. `None` for anything else.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "world" => Some(Self::World),
            "resource_pack" => Some(Self::ResourcePack),
            "behavior_pack" => Some(Self::BehaviorPack),
            _ => None,
        }
    }

    /// The kind as [`ItemKind::parse`] reads it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::World => "world",
            Self::ResourcePack => PackKind::ResourcePack.as_str(),
            Self::BehaviorPack => PackKind::BehaviorPack.as_str(),
        }
    }

    /// The folder in the game data folder that holds items of this kind.
    const fn folder(self) -> &'static str {
        match self {
            Self::World => WORLDS_FOLDER,
            Self::ResourcePack => PackKind::ResourcePack.folder(),
            Self::BehaviorPack => PackKind::BehaviorPack.folder(),
        }
    }

    /// The picture file in an item's folder.
    fn icon_file(self) -> &'static str {
        match self {
            Self::World => ICON_FILE,
            Self::ResourcePack | Self::BehaviorPack => PACK_ICON_FILE,
        }
    }

    /// The kind in words, as messages name it.
    fn noun(self) -> &'static str {
        match self {
            Self::World => "world",
            Self::ResourcePack => "resource pack",
            Self::BehaviorPack => "behavior pack",
        }
    }
}

impl From<PackKind> for ItemKind {
    fn from(kind: PackKind) -> Self {
        match kind {
            PackKind::ResourcePack => Self::ResourcePack,
            PackKind::BehaviorPack => Self::BehaviorPack,
        }
    }
}

/// How an icon's bytes are encoded, as its first bytes say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IconFormat {
    Jpeg,
    Png,
}

impl IconFormat {
    /// `jpeg` or `png`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Png => "png",
        }
    }

    /// The format `bytes` start with, whatever the file is called.
    fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(&JPEG_START) {
            Some(Self::Jpeg)
        } else if bytes.starts_with(&PNG_SIGNATURE) {
            Some(Self::Png)
        } else {
            None
        }
    }
}

/// A world's or pack's picture, as the file holds it. Holds no path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    format: IconFormat,
    bytes: Vec<u8>,
}

impl Icon {
    pub fn format(&self) -> IconFormat {
        self.format
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// The icon as a `data:image/jpeg;base64,...` or `data:image/png;base64,...` URL, which a page can show without
    /// access to the file.
    pub fn data_url(&self) -> String {
        let mut url = format!("data:image/{};base64,", self.format.as_str());
        STANDARD.encode_string(&self.bytes, &mut url);
        url
    }
}

/// One pack. Holds no path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pack {
    kind: PackKind,
    id: String,
    name: String,
    uuid: Option<String>,
    version: Option<String>,
    has_icon: bool,
}

impl Pack {
    pub fn kind(&self) -> PackKind {
        self.kind
    }

    /// The pack's folder name. Unique within its kind only.
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The manifest's `header.uuid`, cleaned as a name is, or `None` without a readable one. For showing only: two
    /// packs whose manifests give different texts can show the same one.
    pub fn uuid(&self) -> Option<&str> {
        self.uuid.as_deref()
    }

    /// The manifest's `header.version` as dotted text, or `None` without a readable one.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// Whether `pack_icon.png` is a regular file.
    pub fn has_icon(&self) -> bool {
        self.has_icon
    }
}

/// The worlds of the profile `profile_id`, newest played first, then by name, then by id; never played last.
pub fn worlds(data_dir: &Path, profile_id: &str) -> Result<Vec<World>, ContentError> {
    known_profile(data_dir, profile_id)?;
    let Some(folder) = content_folder(data_dir, profile_id, WORLDS_FOLDER)? else {
        return Ok(Vec::new());
    };
    let mut worlds: Vec<World> = folders(&folder)?
        .into_iter()
        .map(|(id, path)| world(&path, id))
        .collect();
    worlds.sort_by(|a, b| {
        Reverse(a.last_played)
            .cmp(&Reverse(b.last_played))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(worlds)
}

/// The packs of the profile `profile_id`, resource packs and behaviour packs together, by name, then kind, then id.
pub fn packs(data_dir: &Path, profile_id: &str) -> Result<Vec<Pack>, ContentError> {
    known_profile(data_dir, profile_id)?;
    let mut packs = Vec::new();
    for kind in [PackKind::ResourcePack, PackKind::BehaviorPack] {
        let Some(folder) = content_folder(data_dir, profile_id, kind.folder())? else {
            continue;
        };
        for (id, path) in folders(&folder)? {
            packs.push(pack(&path, kind, id));
        }
    }
    packs.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(packs)
}

/// The icon of the `kind` item `id` in the profile `profile_id`: `world_icon.jpeg` for a world, `pack_icon.png` for
/// a pack, typed by its first bytes rather than its name. `None` when the file is missing, not a regular file, a
/// link, over [`ICON_READ_MAX`] bytes, or neither a JPEG nor a PNG. An id [`item_folder`] refuses is
/// [`ContentError::UnknownItem`].
pub fn icon(
    data_dir: &Path,
    profile_id: &str,
    kind: ItemKind,
    id: &str,
) -> Result<Option<Icon>, ContentError> {
    let folder = item_folder(data_dir, profile_id, kind, id)?;
    Ok(read_icon(&folder.join(kind.icon_file())))
}

/// The folder of the `kind` item `id` in the profile `profile_id`. The id must be one the listing shows: a single
/// path component that is not empty, starts with no `.`, holds no `/` and no control character (NUL among them),
/// and names a folder, not a link, of that kind. Anything else is [`ContentError::UnknownItem`].
pub fn item_folder(
    data_dir: &Path,
    profile_id: &str,
    kind: ItemKind,
    id: &str,
) -> Result<PathBuf, ContentError> {
    known_profile(data_dir, profile_id)?;
    let unknown = || ContentError::UnknownItem {
        kind,
        id: id.to_owned(),
    };
    if id.is_empty() || id.starts_with('.') || id.contains('/') || id.chars().any(char::is_control)
    {
        return Err(unknown());
    }
    let Some(parent) = content_folder(data_dir, profile_id, kind.folder())? else {
        return Err(unknown());
    };
    let folder = parent.join(id);
    match fs::symlink_metadata(&folder) {
        Ok(meta) if meta.is_dir() => Ok(folder),
        Ok(_) => Err(unknown()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(unknown()),
        Err(error) => Err(ContentError::Read(error)),
    }
}

/// The icon file at `path`, or `None` for the cases [`icon`] lists. The size is checked before any byte is read.
fn read_icon(path: &Path) -> Option<Icon> {
    let (file, meta) = open_regular(path)?;
    if meta.len() > ICON_READ_MAX {
        return None;
    }
    let mut bytes = Vec::new();
    // The file can grow between the size check and the read; one byte past the cap catches that.
    file.take(ICON_READ_MAX + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > ICON_READ_MAX {
        return None;
    }
    let format = IconFormat::sniff(&bytes)?;
    Some(Icon { format, bytes })
}

/// The folders in `folder`, each as its name and path, leaving out the entries the module docs say are skipped.
fn folders(folder: &Path) -> Result<Vec<(String, PathBuf)>, ContentError> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).map_err(ContentError::Read)? {
        let entry = entry.map_err(ContentError::Read)?;
        // An id is the folder name as it is, so one that is not UTF-8 or holds a control character, which no
        // game-made world or pack has, is skipped rather than shown changed or breaking a line of output.
        let Ok(id) = entry.file_name().into_string() else {
            continue;
        };
        let is_folder = entry.file_type().map_err(ContentError::Read)?.is_dir();
        if id.starts_with('.') || id.chars().any(char::is_control) || !is_folder {
            continue;
        }
        found.push((id, entry.path()));
    }
    Ok(found)
}

/// Refuses an id no profile has. A data folder without a profiles file has no profiles yet, and gets none written.
fn known_profile(data_dir: &Path, profile_id: &str) -> Result<(), ContentError> {
    let unknown = || ContentError::UnknownProfile {
        id: profile_id.to_owned(),
    };
    if fs::symlink_metadata(data_dir.join(PROFILES_FILE)).is_err() {
        return Err(unknown());
    }
    profiles::list(data_dir)?
        .iter()
        .any(|profile| profile.id() == profile_id)
        .then_some(())
        .ok_or_else(unknown)
}

/// Takes the lock on the profiles and refuses an id no profile has. Until the lock is dropped the profile is not deleted,
/// so what is made in its folder meanwhile is there for a later delete to find.
fn lock_known_profile(data_dir: &Path, profile_id: &str) -> Result<profiles::Lock, ContentError> {
    let lock = profiles::Lock::take(data_dir)?;
    known_profile(data_dir, profile_id)?;
    Ok(lock)
}

/// The folder `last` in the profile's game data folder, or `None` while it or a folder above it does not exist.
/// Checks each folder from `profile-data` down, so none is followed if it is a link.
fn content_folder(
    data_dir: &Path,
    profile_id: &str,
    last: &'static str,
) -> Result<Option<PathBuf>, ContentError> {
    let (folder, steps) = content_steps(data_dir, profile_id, last);
    for (step, label) in steps {
        if !exists_unlinked(&step, label)? {
            return Ok(None);
        }
    }
    Ok(Some(folder))
}

/// The folder [`content_folder`] gives, making it and those above it that are missing. A link is refused as there.
fn make_content_folder(
    data_dir: &Path,
    profile_id: &str,
    last: &'static str,
) -> Result<PathBuf, ContentError> {
    let (folder, steps) = content_steps(data_dir, profile_id, last);
    for (step, label) in steps {
        if exists_unlinked(&step, label)? {
            continue;
        }
        match fs::create_dir(&step) {
            Ok(()) => {}
            // Another import, or the game, made it since the check.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                exists_unlinked(&step, label)?;
            }
            Err(error) => return Err(ContentError::Write(error)),
        }
    }
    Ok(folder)
}

/// The folder `last` in the profile's game data folder, and each folder from `profile-data` down to it with the
/// name [`ContentError::LinkedFolder`] gives it.
fn content_steps(
    data_dir: &Path,
    profile_id: &str,
    last: &'static str,
) -> (PathBuf, Vec<(PathBuf, &'static str)>) {
    let mut folder = paths::profile_data_dir(data_dir, profile_id);
    let mut steps = vec![
        (data_dir.join(paths::PROFILE_DATA_DIR), "profile-data"),
        (folder.clone(), "profile"),
    ];
    for part in GAME_DATA_PATH.into_iter().chain([last]) {
        folder.push(part);
        steps.push((folder.clone(), part));
    }
    (folder, steps)
}

/// Whether `folder` exists. A symbolic link in its place is [`ContentError::LinkedFolder`] with `label`.
fn exists_unlinked(folder: &Path, label: &'static str) -> Result<bool, ContentError> {
    match fs::symlink_metadata(folder) {
        Ok(meta) if meta.is_symlink() => Err(ContentError::LinkedFolder { folder: label }),
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(ContentError::Read(error)),
    }
}

fn world(folder: &Path, id: String) -> World {
    let name = read_name(&folder.join(LEVEL_NAME_FILE))
        .map(|line| clean_name(&line))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| id.clone());
    let last_played = regular(&folder.join(LEVEL_DAT_FILE))
        .and_then(|meta| meta.modified().ok())
        .map(|time| match time.duration_since(UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_secs()).unwrap_or(i64::MAX),
            Err(before) => i64::try_from(before.duration().as_secs()).map_or(i64::MIN, |s| -s),
        });
    let has_icon = regular(&folder.join(ICON_FILE)).is_some();
    World {
        id,
        name,
        last_played,
        has_icon,
    }
}

/// The metadata of `path` when it is a regular file, not a link to one.
fn regular(path: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(path)
        .ok()
        .filter(fs::Metadata::is_file)
}

/// The manifest of the pack in `folder`, or `None` when it is missing, not a regular file, a link, longer than
/// [`MANIFEST_READ_MAX`], or not JSON.
fn read_manifest(folder: &Path) -> Option<Manifest> {
    #[cfg(test)]
    tests::MANIFESTS_READ.with_borrow_mut(|read| read.push(folder.to_path_buf()));
    let (bytes, _) = read_start(&folder.join(MANIFEST_FILE), MANIFEST_READ_MAX)?;
    manifest::parse(&bytes).ok()
}

fn pack(folder: &Path, kind: PackKind, id: String) -> Pack {
    let manifest = read_manifest(folder).unwrap_or_default();
    let name = manifest
        .name()
        .and_then(|name| {
            let lang = read_start(&folder.join(manifest::EN_US_LANG_FILE), LANG_READ_MAX);
            let lang = lang.as_ref().map(|(bytes, cut)| {
                if *cut {
                    manifest::whole_lines(bytes)
                } else {
                    bytes
                }
            });
            manifest::display_name(name, lang)
        })
        .unwrap_or_else(|| id.clone());
    Pack {
        kind,
        id,
        name,
        uuid: manifest
            .uuid()
            .map(clean_name)
            .filter(|uuid| !uuid.is_empty()),
        version: manifest.version().map(str::to_owned),
        has_icon: regular(&folder.join(PACK_ICON_FILE)).is_some(),
    }
}

/// The first `max` bytes of the regular file at `path`, and whether the file goes on past them; `None` when the
/// file is missing, not a regular file, a link, or cannot be read.
fn read_start(path: &Path, max: usize) -> Option<(Vec<u8>, bool)> {
    let (file, _) = open_regular(path)?;
    let mut bytes = Vec::new();
    // One byte past the limit tells a file of exactly `max` bytes from a longer one.
    file.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
    let cut = bytes.len() > max;
    bytes.truncate(max);
    Some((bytes, cut))
}

/// The regular file at `path`, opened for reading, and its metadata; `None` when the file is missing, not a regular
/// file, a link, or cannot be opened.
fn open_regular(path: &Path) -> Option<(fs::File, fs::Metadata)> {
    // O_NONBLOCK keeps a FIFO put in the file's place from blocking the open; it changes nothing for a regular file.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    meta.is_file().then_some((file, meta))
}

/// The first line of the name file, from its first [`NAME_READ_MAX`] bytes, or `None` when the file is missing,
/// not a regular file, a link, or not UTF-8. A character cut by the byte limit is dropped, not taken as invalid.
fn read_name(path: &Path) -> Option<String> {
    let (bytes, cut) = read_start(path, NAME_READ_MAX)?;
    let line = match bytes.iter().position(|&b| b == b'\n') {
        Some(end) => &bytes[..end],
        None => &bytes[..],
    };
    let whole_line = line.len() < bytes.len() || !cut;
    match std::str::from_utf8(line) {
        Ok(text) => Some(text.to_owned()),
        Err(error) if !whole_line && error.error_len().is_none() => {
            Some(String::from_utf8_lossy(&line[..error.valid_up_to()]).into_owned())
        }
        Err(_) => None,
    }
}

/// Characters a name must not carry into the UI: control characters, the line and paragraph separators, and the
/// invisible format characters that reorder or hide the text around them (the zero-width space, the direction
/// marks, embeddings, overrides and isolates, word joiners and invisible operators, the byte order mark). The
/// zero-width non-joiner and joiner (U+200C, U+200D) stay, as scripts such as Persian and Devanagari and joined
/// emoji need them.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{200b}'
                | '\u{200e}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206f}'
                | '\u{feff}'
        )
}

/// `line` with each formatting code (`§` and the character after it) and every [`hidden`] character removed,
/// trimmed, and cut to [`WORLD_NAME_MAX_CHARS`] characters.
fn clean_name(line: &str) -> String {
    let mut kept = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == FORMAT_MARK {
            chars.next();
        } else if !hidden(c) {
            kept.push(c);
        }
    }
    let cut: String = kept.trim().chars().take(WORLD_NAME_MAX_CHARS).collect();
    cut.trim_end().to_owned()
}

/// `unix_secs` as `YYYY-MM-DD HH:MM` in UTC.
pub fn utc_minute(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let of_day = unix_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        of_day / 3600,
        of_day % 3600 / 60
    )
}

/// The proleptic Gregorian date `days` after 1970-01-01, by Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Why reading or changing a profile's content failed. Holds no path.
#[derive(Debug)]
pub enum ContentError {
    UnknownProfile {
        id: String,
    },
    /// The profiles file could not be read.
    Profiles(ProfileError),
    /// A folder on the way to the content is a symbolic link: `profile-data`, `profile` (the profile's own
    /// folder), `games`, `com.mojang`, `minecraftWorlds`, `resource_packs`, `behavior_packs` or `minecraftpe`,
    /// and in a [`copy`] `development_resource_packs` or `development_behavior_packs`.
    LinkedFolder {
        folder: &'static str,
    },
    Read(io::Error),
    /// No folder of this kind has the id, or the id is not one a listing shows ([`item_folder`]).
    UnknownItem {
        kind: ItemKind,
        id: String,
    },
    /// The file to import is not one bmac imports: another extension, not a zip, or no world or pack in it. For an
    /// add-on, that can be so of a file in it.
    NotContent,
    /// The pack to import is neither a resource pack nor a behaviour pack: a skin pack or a world template, say.
    Unsupported,
    /// The add-on to import holds two packs of one kind with the same uuid, of which a profile can have only one.
    RepeatedPack,
    /// The file to import could not be opened or unpacked. Never the [`ArchiveError`]s that have a variant here:
    /// see the conversion.
    Archive(Box<ArchiveError>),
    /// The profile's game is running, and it reads and writes these folders.
    Playing,
    /// Whether the profile's game is running could not be told, for this reason.
    GameCheck(String),
    /// A file system error while changing the profile's game data.
    Write(io::Error),
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownProfile { id } => write!(f, "no profile has the id {id:?}"),
            Self::Profiles(error) => write!(f, "{error}"),
            Self::LinkedFolder {
                folder: "profile-data",
            } => f.write_str(
                "the folder of every profile's game data is a symbolic link; bmac does not follow it",
            ),
            Self::LinkedFolder { folder: "profile" } => f.write_str(
                "the profile's game data folder is a symbolic link; bmac does not follow it",
            ),
            Self::LinkedFolder { folder } => write!(
                f,
                "the {folder} folder in the profile's game data is a symbolic link; bmac does not follow it"
            ),
            Self::Read(error) => write!(f, "could not read the profile's game data: {error}"),
            Self::UnknownItem { kind, id } => write!(f, "no {} has the id {id:?}", kind.noun()),
            Self::NotContent => f.write_str(
                "the file is not a complete Minecraft world (.mcworld), pack (.mcpack) or add-on (.mcaddon)",
            ),
            Self::Unsupported => f.write_str(
                "the pack is neither a resource pack nor a behavior pack, the only kinds bmac imports",
            ),
            Self::RepeatedPack => f.write_str(
                "the add-on holds two packs of the same kind with the same uuid; a profile can have only one of them",
            ),
            Self::Archive(error) => write!(f, "{error}"),
            Self::Playing => {
                f.write_str("the profile's game is running; \"bmac stop\" stops it")
            }
            Self::GameCheck(reason) => {
                write!(f, "could not check whether the profile's game is running: {reason}")
            }
            Self::Write(error) => {
                write!(f, "could not write to the profile's game data: {error}")
            }
        }
    }
}

impl std::error::Error for ContentError {}

impl From<ProfileError> for ContentError {
    fn from(error: ProfileError) -> Self {
        Self::Profiles(error)
    }
}

impl From<ArchiveError> for ContentError {
    fn from(error: ArchiveError) -> Self {
        match error {
            ArchiveError::Content(error) => error,
            ArchiveError::NotAFile | ArchiveError::Zip(_) => Self::NotContent,
            ArchiveError::Write(error) => Self::Write(error),
            error => Self::Archive(Box::new(error)),
        }
    }
}
