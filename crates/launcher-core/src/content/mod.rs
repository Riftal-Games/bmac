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
//! Entries whose name starts with `.`, holds a control character or is not UTF-8 are skipped, as are files.
//! Nothing here follows a symbolic link: a linked folder on the way to the worlds or packs is an error, and a
//! linked world or pack folder, or a linked file in one, counts as absent. Nothing here writes, so a profile that
//! has never run lists nothing rather than gaining folders.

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

use rustix::fs::OFlags;
use serde::Serialize;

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
    fn folder(self) -> &'static str {
        match self {
            Self::ResourcePack => "resource_packs",
            Self::BehaviorPack => "behavior_packs",
        }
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

    /// The manifest's `header.uuid`, or `None` without a readable one.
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

/// The folder `last` in the profile's game data folder, or `None` while it or a folder above it does not exist.
/// Checks each folder from `profile-data` down, so none is followed if it is a link.
fn content_folder(
    data_dir: &Path,
    profile_id: &str,
    last: &'static str,
) -> Result<Option<PathBuf>, ContentError> {
    let profile_folder = paths::profile_data_dir(data_dir, profile_id);
    let steps =
        [
            (data_dir.join(paths::PROFILE_DATA_DIR), "profile-data"),
            (profile_folder.clone(), "profile"),
        ]
        .into_iter()
        .chain(GAME_DATA_PATH.iter().chain([&last]).scan(
            profile_folder,
            |folder, part| {
                folder.push(part);
                Some((folder.clone(), *part))
            },
        ));
    let mut last = None;
    for (folder, label) in steps {
        match fs::symlink_metadata(&folder) {
            Ok(meta) if meta.is_symlink() => {
                return Err(ContentError::LinkedFolder { folder: label });
            }
            Ok(_) => last = Some(folder),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(ContentError::Read(error)),
        }
    }
    Ok(last)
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

fn pack(folder: &Path, kind: PackKind, id: String) -> Pack {
    let manifest = read_start(&folder.join(MANIFEST_FILE), MANIFEST_READ_MAX)
        .and_then(|(bytes, _)| manifest::parse(&bytes).ok())
        .unwrap_or_default();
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
        uuid: manifest.uuid().map(str::to_owned),
        version: manifest.version().map(str::to_owned),
        has_icon: regular(&folder.join(PACK_ICON_FILE)).is_some(),
    }
}

/// The first `max` bytes of the regular file at `path`, and whether the file goes on past them; `None` when the
/// file is missing, not a regular file, a link, or cannot be read.
fn read_start(path: &Path, max: usize) -> Option<(Vec<u8>, bool)> {
    // O_NONBLOCK keeps a FIFO put in the file's place from blocking the open; it changes nothing for a regular file.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    // One byte past the limit tells a file of exactly `max` bytes from a longer one.
    file.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
    let cut = bytes.len() > max;
    bytes.truncate(max);
    Some((bytes, cut))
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

/// Why listing a profile's content failed. Holds no path.
#[derive(Debug)]
pub enum ContentError {
    UnknownProfile {
        id: String,
    },
    /// The profiles file could not be read.
    Profiles(ProfileError),
    /// A folder on the way to the content is a symbolic link: `profile-data`, `profile` (the profile's own
    /// folder), `games`, `com.mojang`, `minecraftWorlds`, `resource_packs` or `behavior_packs`.
    LinkedFolder {
        folder: &'static str,
    },
    Read(io::Error),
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
        }
    }
}

impl std::error::Error for ContentError {}

impl From<ProfileError> for ContentError {
    fn from(error: ProfileError) -> Self {
        Self::Profiles(error)
    }
}
