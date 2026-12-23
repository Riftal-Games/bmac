//! The launcher's profiles, kept in `<data dir>/profiles.json`.
//!
//! A profile is an id, a name, a game version or none (ADR-008), and the size its game's window opens at or none.
//! The file looks like
//! `{"schema":2,"next_id":2,"profiles":[{"id":"p1","name":"Default","version":"1.21.72.01","window":null}]}`, with
//! `{"width":1600,"height":900}` for a window size, and keeps profiles in creation order. Ids are `p<n>` with `n`
//! taken from `next_id`, which only grows, so an id is never reused after a delete and names the profile's data
//! folder ([`crate::paths::profile_data_dir`]). Should something have the place of a new profile's data folder, no
//! profile owns it, so it is moved aside before the profile is written and the new profile starts without its worlds.
//! An id whose place cannot be freed is skipped.
//!
//! The first read of a data folder with no file writes one profile, "Default", with the newest installed version.
//! A file this build cannot read, cannot parse, or that has a newer `schema` is an error and is left as it is.
//!
//! Every change to the file's shape, a new field included, bumps `schema`, and the build that bumps it upgrades
//! files of every older schema when it reads them. The upgraded file is written with the next change, not by the
//! read. A file with a field its schema does not have is refused, never rewritten without it.
//!
//! Schema 1 has no `window`.
//!
//! Every write goes to a temp file in the data folder that is then renamed over `profiles.json`, so a reader sees
//! the old file or the new one, never half of one. Every change reads the file and writes it back under an exclusive
//! `flock` on the data folder, so changes made at once by the CLI, the app and their threads follow one another
//! and none is lost. A change that has waited [`LOCK_WAIT`] for its turn fails. A read takes no lock.

mod delete;
mod duplicate;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rustix::fs::OFlags;
use serde::{Deserialize, Serialize};

pub use self::delete::{DeleteDataError, delete_with_data};
pub use self::duplicate::{DuplicateError, duplicate};
use crate::content::copy;
use crate::install::plain_name;
use crate::installed::{self, InstalledError};

/// The file's name in the data folder.
pub const PROFILES_FILE: &str = "profiles.json";

/// The name of the profile the first read writes.
pub const DEFAULT_NAME: &str = "Default";

/// The longest name, in characters, after trimming.
pub const NAME_MAX_CHARS: usize = 40;

/// How long a change waits for others to finish. Each takes milliseconds, and a duplicate that waits keeps every game
/// from starting, so the wait has an end.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// The time between two tries for the lock.
const LOCK_POLL: Duration = Duration::from_millis(10);

const COPY_SUFFIX: &str = " copy";

const SCHEMA: u64 = 2;
const ID_PREFIX: &str = "p";

/// One profile. Holds no path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    id: String,
    name: String,
    version: Option<String>,
    window: Option<WindowSize>,
}

impl Profile {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The game version's name, or `None` when the profile has none yet.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The size the game's window opens at, or `None` for the launch's default.
    pub fn window(&self) -> Option<WindowSize> {
        self.window
    }
}

/// The size of a game window's content, in points, from [`WindowSize::MIN`] to [`WindowSize::MAX`] on each side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Sides")]
pub struct WindowSize {
    width: u32,
    height: u32,
}

impl WindowSize {
    pub const MIN: Self = Self {
        width: 640,
        height: 360,
    };
    pub const MAX: Self = Self {
        width: 7680,
        height: 4320,
    };

    pub fn new(width: u32, height: u32) -> Result<Self, BadWindowSize> {
        let fits = (Self::MIN.width..=Self::MAX.width).contains(&width)
            && (Self::MIN.height..=Self::MAX.height).contains(&height);
        if fits {
            Ok(Self { width, height })
        } else {
            Err(BadWindowSize)
        }
    }

    pub fn width(self) -> u32 {
        self.width
    }

    pub fn height(self) -> u32 {
        self.height
    }
}

/// Written as `<width>x<height>`.
impl fmt::Display for WindowSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

/// A [`WindowSize`] as stored, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sides {
    width: u32,
    height: u32,
}

impl TryFrom<Sides> for WindowSize {
    type Error = BadWindowSize;

    fn try_from(sides: Sides) -> Result<Self, BadWindowSize> {
        Self::new(sides.width, sides.height)
    }
}

/// A window size outside [`WindowSize::MIN`] to [`WindowSize::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadWindowSize;

impl fmt::Display for BadWindowSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a window size is from {} to {}",
            WindowSize::MIN,
            WindowSize::MAX
        )
    }
}

impl std::error::Error for BadWindowSize {}

/// The file as stored, schema 2. An unknown field is refused rather than dropped, so a rewrite never loses data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Store {
    schema: u64,
    next_id: u64,
    profiles: Vec<Profile>,
}

/// The file as stored, schema 1.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoreV1 {
    #[serde(rename = "schema")]
    _schema: u64,
    next_id: u64,
    profiles: Vec<ProfileV1>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileV1 {
    id: String,
    name: String,
    version: Option<String>,
}

impl From<StoreV1> for Store {
    fn from(old: StoreV1) -> Self {
        Self {
            schema: SCHEMA,
            next_id: old.next_id,
            profiles: old
                .profiles
                .into_iter()
                .map(|ProfileV1 { id, name, version }| Profile {
                    id,
                    name,
                    version,
                    window: None,
                })
                .collect(),
        }
    }
}

/// The profiles in creation order. On a data folder with no profiles file, creates the folder if needed and writes
/// the default profile first.
pub fn list(data_dir: &Path) -> Result<Vec<Profile>, ProfileError> {
    let (store, fresh) = load(data_dir)?;
    if !fresh {
        return Ok(store.profiles);
    }
    // Another thread or process may write the file before this one has the lock.
    let _lock = Lock::take(data_dir)?;
    let (store, fresh) = load(data_dir)?;
    if fresh {
        save(data_dir, &store)?;
    }
    Ok(store.profiles)
}

/// Appends a profile with a fresh id. `name` is trimmed; `version`, when given, must be a plain version name.
pub fn create(data_dir: &Path, name: &str, version: Option<&str>) -> Result<Profile, ProfileError> {
    let name = checked_name(name)?;
    let version = version.map(checked_version).transpose()?;
    change(data_dir, |store| {
        append(data_dir, store, name, version, None)
    })
}

/// Gives the profile `id` a new name, trimmed.
pub fn rename(data_dir: &Path, id: &str, name: &str) -> Result<Profile, ProfileError> {
    let name = checked_name(name)?;
    change(data_dir, |store| {
        let profile = find(store, id)?;
        profile.name = name;
        Ok(profile.clone())
    })
}

/// Sets the game version of the profile `id`. The version need not be installed.
pub fn set_version(data_dir: &Path, id: &str, version: &str) -> Result<Profile, ProfileError> {
    let version = checked_version(version)?;
    change(data_dir, |store| {
        let profile = find(store, id)?;
        profile.version = Some(version);
        Ok(profile.clone())
    })
}

/// Sets the size the game window of the profile `id` opens at, or clears it with `None`.
pub fn set_window(
    data_dir: &Path,
    id: &str,
    window: Option<WindowSize>,
) -> Result<Profile, ProfileError> {
    change(data_dir, |store| {
        let profile = find(store, id)?;
        profile.window = window;
        Ok(profile.clone())
    })
}

/// Deletes the profile `id` from the list. The last profile is never deleted, so there is always one to select. Its
/// worlds, logs and cache stay on the disk, where no profile shows them; [`delete_with_data`] removes them too.
pub fn delete(data_dir: &Path, id: &str) -> Result<(), ProfileError> {
    change(data_dir, |store| unlist(store, id))
}

/// Takes the profile `id` out of `store`, unless it is the last one.
fn unlist(store: &mut Store, id: &str) -> Result<(), ProfileError> {
    let index = store
        .profiles
        .iter()
        .position(|profile| profile.id == id)
        .ok_or_else(|| unknown(id))?;
    if store.profiles.len() == 1 {
        return Err(ProfileError::LastProfile);
    }
    store.profiles.remove(index);
    Ok(())
}

fn change<T>(
    data_dir: &Path,
    edit: impl FnOnce(&mut Store) -> Result<T, ProfileError>,
) -> Result<T, ProfileError> {
    let _lock = Lock::take(data_dir)?;
    let (mut store, _) = load(data_dir)?;
    let result = edit(&mut store)?;
    save(data_dir, &store)?;
    Ok(result)
}

/// The right to change the profiles file: an exclusive `flock` on the data folder, released when dropped or when the
/// process ends. Another take waits until then, on the thread that holds it too. While it is held no profile is deleted
/// or gets its folders taken out.
///
/// Whoever holds it may not wait for a [`launch::Claim`](crate::launch::Claim), whose holder can wait for it.
pub(crate) struct Lock {
    _folder: File,
}

impl Lock {
    /// Waits for the lock for up to [`LOCK_WAIT`], making the data folder if it is missing.
    pub(crate) fn take(data_dir: &Path) -> Result<Self, ProfileError> {
        refuse_linked(data_dir)?;
        fs::create_dir_all(data_dir).map_err(ProfileError::Write)?;
        let folder = OpenOptions::new()
            .read(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::DIRECTORY).bits() as i32)
            .open(data_dir)
            .map_err(ProfileError::Write)?;
        let start = Instant::now();
        loop {
            match folder.try_lock() {
                Ok(()) => return Ok(Self { _folder: folder }),
                Err(TryLockError::WouldBlock) if start.elapsed() < LOCK_WAIT => {
                    thread::sleep(LOCK_POLL);
                }
                Err(TryLockError::WouldBlock) => {
                    let why = format!(
                        "another bmac has kept it in use for {} seconds; try again",
                        LOCK_WAIT.as_secs()
                    );
                    return Err(ProfileError::Write(io::Error::new(
                        io::ErrorKind::TimedOut,
                        why,
                    )));
                }
                Err(TryLockError::Error(error)) => return Err(ProfileError::Write(error)),
            }
        }
    }
}

fn refuse_linked(data_dir: &Path) -> Result<(), ProfileError> {
    if fs::symlink_metadata(data_dir).is_ok_and(|meta| meta.is_symlink()) {
        return Err(ProfileError::LinkedFolder);
    }
    Ok(())
}

/// Adds a profile with a fresh id to `store`, and frees the place of its data folder. Hold the [`Lock`] until `store`
/// is written, so that no other new profile gets the id. Skips an id whose place cannot be freed.
fn append(
    data_dir: &Path,
    store: &mut Store,
    name: String,
    version: Option<String>,
    window: Option<WindowSize>,
) -> Result<Profile, ProfileError> {
    let id = loop {
        let id = id_for(store.next_id);
        store.next_id = store
            .next_id
            .checked_add(1)
            .ok_or_else(|| ProfileError::Invalid("no ids are left".into()))?;
        let free = copy::free_place(data_dir, &id).map_err(|error| {
            ProfileError::Write(io::Error::new(
                error.kind(),
                format!("the folder of the profiles' game data cannot be looked into: {error}"),
            ))
        })?;
        if free {
            break id;
        }
    };
    let profile = Profile {
        id,
        name,
        version,
        window,
    };
    store.profiles.push(profile.clone());
    Ok(profile)
}

fn find<'a>(store: &'a mut Store, id: &str) -> Result<&'a mut Profile, ProfileError> {
    store
        .profiles
        .iter_mut()
        .find(|profile| profile.id == id)
        .ok_or_else(|| unknown(id))
}

fn unknown(id: &str) -> ProfileError {
    ProfileError::UnknownId { id: id.to_owned() }
}

fn id_for(number: u64) -> String {
    format!("{ID_PREFIX}{number}")
}

/// The stored profiles, and whether they are the default ones, not yet written because the file is missing.
fn load(data_dir: &Path) -> Result<(Store, bool), ProfileError> {
    refuse_linked(data_dir)?;
    let path = data_dir.join(PROFILES_FILE);
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_symlink() => return Err(ProfileError::LinkedFile),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((first_store(data_dir)?, true));
        }
        Err(error) => return Err(ProfileError::Read(error)),
    }
    let bytes = fs::read(&path).map_err(ProfileError::Read)?;
    Ok((parse(&bytes)?, false))
}

fn first_store(data_dir: &Path) -> Result<Store, ProfileError> {
    let version = installed::list(data_dir)
        .map_err(ProfileError::Versions)?
        .first()
        .map(|version| version.name().to_owned());
    Ok(Store {
        schema: SCHEMA,
        next_id: 2,
        profiles: vec![Profile {
            id: id_for(1),
            name: DEFAULT_NAME.to_owned(),
            version,
            window: None,
        }],
    })
}

/// Reads `schema` before the rest, so a newer file is reported as newer rather than as a shape this build
/// does not know.
fn parse(bytes: &[u8]) -> Result<Store, ProfileError> {
    let invalid = |error: serde_json::Error| ProfileError::Invalid(error.to_string());
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(invalid)?;
    let store: Store = match value.get("schema").and_then(serde_json::Value::as_u64) {
        Some(1) => serde_json::from_value::<StoreV1>(value)
            .map_err(invalid)?
            .into(),
        Some(SCHEMA) => serde_json::from_value(value).map_err(invalid)?,
        Some(schema) if schema > SCHEMA => return Err(ProfileError::NewerSchema { schema }),
        _ => {
            return Err(ProfileError::Invalid(
                "the schema is missing or unknown".into(),
            ));
        }
    };
    check(&store)?;
    Ok(store)
}

/// A hand-edited file must still hold what this module would write, or a later write could reuse an id or keep
/// a name or version the setters refuse.
fn check(store: &Store) -> Result<(), ProfileError> {
    let invalid = |reason: &str| Err(ProfileError::Invalid(reason.to_owned()));
    if store.profiles.is_empty() {
        return invalid("it holds no profile");
    }
    let mut seen = HashSet::new();
    for profile in &store.profiles {
        let number = profile
            .id
            .strip_prefix(ID_PREFIX)
            .and_then(|digits| digits.parse::<u64>().ok())
            .filter(|&number| number >= 1 && id_for(number) == profile.id);
        match number {
            None => return invalid("a profile id is not p<number>"),
            Some(number) if number >= store.next_id => {
                return invalid("a profile id is not below next_id");
            }
            Some(_) => {}
        }
        if !seen.insert(&profile.id) {
            return invalid("two profiles have the same id");
        }
        if checked_name(&profile.name).ok().as_ref() != Some(&profile.name) {
            return invalid("a profile name is not a valid name");
        }
        if profile.version.as_deref().is_some_and(|v| !plain_name(v)) {
            return invalid("a profile version is not a plain version name");
        }
    }
    Ok(())
}

/// Characters that draw nothing, or move or break the text around them: control characters (Cc), format
/// characters (Cf, as of Unicode 16, such as the right-to-left override) and the line and paragraph separators
/// (Zl, Zp). Spaces (Zs) are allowed, and so are the zero-width non-joiner and joiner (U+200C, U+200D), which
/// scripts such as Persian and Devanagari and joined emoji need.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}'
                | '\u{600}'..='\u{605}'
                | '\u{61c}'
                | '\u{6dd}'
                | '\u{70f}'
                | '\u{890}'..='\u{891}'
                | '\u{8e2}'
                | '\u{180e}'
                | '\u{200b}'
                | '\u{200e}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{110bd}'
                | '\u{110cd}'
                | '\u{13430}'..='\u{1343f}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0001}'
                | '\u{e0020}'..='\u{e007f}'
        )
}

fn checked_name(name: &str) -> Result<String, ProfileError> {
    let name = name.trim();
    let chars = name.chars().count();
    if chars == 0 || chars > NAME_MAX_CHARS || name.chars().any(hidden) {
        return Err(ProfileError::BadName);
    }
    Ok(name.to_owned())
}

/// The name of a copy of the profile named `name`. A stored name starts with a visible character or a joiner, never
/// a space, so the part kept is never empty and the result passes [`checked_name`].
fn copy_name(name: &str) -> String {
    let room = NAME_MAX_CHARS - COPY_SUFFIX.chars().count();
    let kept: String = name.chars().take(room).collect();
    format!("{}{COPY_SUFFIX}", kept.trim_end())
}

/// The version becomes a folder name under `versions/`, so it follows install's rule.
fn checked_version(version: &str) -> Result<String, ProfileError> {
    if !plain_name(version) {
        return Err(ProfileError::BadVersion);
    }
    Ok(version.to_owned())
}

/// Tells apart the temp files of two writes in one process; the pid tells apart two processes.
static TEMP_COUNT: AtomicU64 = AtomicU64::new(0);

fn save(data_dir: &Path, store: &Store) -> Result<(), ProfileError> {
    let mut bytes = serde_json::to_vec_pretty(store)
        .map_err(|error| ProfileError::Write(io::Error::other(error)))?;
    bytes.push(b'\n');
    let temp = data_dir.join(format!(
        ".{PROFILES_FILE}.{}-{}.tmp",
        std::process::id(),
        TEMP_COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let result =
        write_new(&temp, &bytes).and_then(|()| fs::rename(&temp, data_dir.join(PROFILES_FILE)));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(ProfileError::Write)
}

/// A temp file left by a process that died with the same pid is removed first; `create_new` then never writes
/// through a link at that name.
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Why a profile call failed. Holds no path.
#[derive(Debug)]
pub enum ProfileError {
    /// After trimming, the name is empty, longer than [`NAME_MAX_CHARS`] or holds a control character.
    BadName,
    /// The version is not a plain version name.
    BadVersion,
    UnknownId {
        id: String,
    },
    LastProfile,
    /// The data folder is a symbolic link.
    LinkedFolder,
    /// `profiles.json` is a symbolic link.
    LinkedFile,
    Read(io::Error),
    /// The file is not JSON, or not the shape of its schema.
    Invalid(String),
    /// The file was written by a newer bmac.
    NewerSchema {
        schema: u64,
    },
    /// The installed versions, read for the default profile, could not be listed.
    Versions(InstalledError),
    Write(io::Error),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadName => write!(
                f,
                "a profile name has 1 to {NAME_MAX_CHARS} characters and no control characters"
            ),
            Self::BadVersion => f.write_str("the version is not a plain version name"),
            Self::UnknownId { id } => write!(f, "no profile has the id {id:?}"),
            Self::LastProfile => f.write_str("the last profile cannot be deleted"),
            Self::LinkedFolder => f.write_str(
                "the data folder is a symbolic link; bmac keeps profiles only in a real folder",
            ),
            Self::LinkedFile => {
                f.write_str(
                "the profiles file is a symbolic link; bmac leaves it as it is, because saving would replace the link with a plain file",
            )
            }
            Self::Read(error) => write!(f, "could not read the profiles file: {error}"),
            Self::Invalid(reason) => write!(
                f,
                "the profiles file is not valid, so bmac leaves it as it is: {reason}"
            ),
            Self::NewerSchema { schema } => write!(
                f,
                "the profiles file has schema {schema}, from a newer bmac; this bmac reads schema {SCHEMA} and \
                 leaves it as it is"
            ),
            Self::Versions(error) => write!(f, "{error}"),
            Self::Write(error) => write!(f, "could not write the profiles file: {error}"),
        }
    }
}

impl std::error::Error for ProfileError {}
