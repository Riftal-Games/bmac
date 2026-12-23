//! Copies one profile's worlds, packs and game options into another profile's data folder.
//!
//! Taken from `<data dir>/profile-data/<profile id>/games/com.mojang/`, and nothing else: all of the [`FOLDERS`], and
//! from `minecraftpe/` the list of active packs and `options.txt` without the lines in [`ACCOUNT_OPTIONS`].
//! The Xbox sign-in is somewhere in the rest of the profile's folder under names bmac does not know
//! (docs/upstream/xbox-sign-in.md), so a copy names what it takes, never what it leaves out.
//!
//! A copy is whole or an error, never part of the source passed off as all of it:
//!
//! - A symbolic link, or anything else that is neither a file nor a folder, is refused. Following a link would copy
//!   from outside the profile, making the same link would let two games write one world, and leaving it out would lose
//!   it without a word.
//! - Every file and folder is looked at again once all are copied, and one that differs from what was read is
//!   [`CopyError::Changed`]. A game cannot run meanwhile, but an import, a delete or another program can write there.
//!
//! The copy is made in `<data dir>/profile-data/.duplicate-<random>/` and moved into place with one rename. That folder
//! is locked and cleaned up as the temp folders of [`archive`] are. On APFS a copied file shares its blocks with the
//! source until one of the two is written to, so a copy takes little space and time.
//!
//! A file that is locked, as Finder's Get Info does it, is copied unlocked: the game rewrites a world's files, so a
//! world with a locked one cannot be played.

use std::fmt;
use std::fs::{self, File, FileTimes, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, CloneFlags, OFlags, RenameFlags, fclonefileat, renameat_with};
use rustix::io::Errno;

use super::archive::{self, TempFolder};
use super::{ContentError, GAME_DATA_PATH, ItemKind, content_folder, exists_unlinked};
use crate::paths;

/// Under the game data folder: the folders copied whole. The two for packs in development are not ones bmac lists, but
/// a world can use a pack in them, and opens without it, and without a word, where it is missing.
const FOLDERS: [&str; 5] = [
    ItemKind::World.folder(),
    ItemKind::ResourcePack.folder(),
    ItemKind::BehaviorPack.folder(),
    "development_resource_packs",
    "development_behavior_packs",
];

/// Under the game data folder: the game's own state, its options among it.
const GAME_STATE_FOLDER: &str = "minecraftpe";

/// Under [`GAME_STATE_FOLDER`]: the game options, one `key:value` line each.
const OPTIONS_FILE: &str = "options.txt";

/// Under [`GAME_STATE_FOLDER`]: which resource packs are active in every world. Missing until the player picks one.
const ACTIVE_PACKS_FILE: &str = "global_resource_packs.json";

/// The options that hold an account's id or the state of a sign-in, which the new profile does not have, rather than a
/// choice of the player's. The game writes them anew, as it does any option its file does not have.
const ACCOUNT_OPTIONS: [&[u8]; 8] = [
    b"last_xuid",
    b"last_minecraft_id",
    b"last_title_account_id",
    b"iap_owning_account",
    b"game_haseverloggedintoxbl",
    b"game_haschosennottosignintoxbl",
    b"number_of_owned_realms",
    b"number_of_friends_realms",
];

/// The file flags that keep a file from being written, renamed and deleted: `UF_IMMUTABLE`, which is Finder's lock,
/// `UF_APPEND`, `SF_IMMUTABLE` and `SF_APPEND`.
const LOCKED: u32 = 0x2 | 0x4 | 0x2_0000 | 0x4_0000;

/// The copied profile folder's name in its temp folder.
const COPIED: &str = "profile";

/// A point a duplicate has reached, where a test can look at what a kill would leave, or get in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// One more file is in the temp folder.
    FileCopied,
    /// All files are, and the second look at the source is still to come.
    AllCopied,
    /// The copy is the new profile's data folder, and the profile is not yet written.
    Placed,
}

/// A finished copy, not yet any profile's. Dropping it removes what is still in its temp folder.
pub(crate) struct Copied(TempFolder);

impl Copied {
    /// Makes the copy the data folder of the profile `profile_id`, which must not have one.
    pub(crate) fn place(&self, data_dir: &Path, profile_id: &str) -> Result<(), CopyError> {
        self.rename(data_dir, profile_id, |copy, profile| (copy, profile))
    }

    /// Undoes [`Copied::place`].
    pub(crate) fn take_back(&self, data_dir: &Path, profile_id: &str) -> Result<(), CopyError> {
        self.rename(data_dir, profile_id, |copy, profile| (profile, copy))
    }

    fn rename(
        &self,
        data_dir: &Path,
        profile_id: &str,
        direction: impl FnOnce(PathBuf, PathBuf) -> (PathBuf, PathBuf),
    ) -> Result<(), CopyError> {
        let (from, to) = direction(
            self.0.path().join(COPIED),
            paths::profile_data_dir(data_dir, profile_id),
        );
        renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)
            .map_err(|errno| write_error(errno.into()))
    }
}

/// Copies what the module docs list of the profile `profile_id`, or gives `None` when it has none of that. Hold the
/// [`Claim`](crate::launch::Claim) meanwhile, so that no game writes to the source.
pub(crate) fn copy(
    data_dir: &Path,
    profile_id: &str,
    reached: &mut dyn FnMut(Step),
) -> Result<Option<Copied>, CopyError> {
    let all_profiles = data_dir.join(paths::PROFILE_DATA_DIR);
    if !exists_unlinked(&all_profiles, "profile-data")? {
        return Ok(None);
    }
    archive::remove_leftovers(&all_profiles);

    let mut folders = Vec::with_capacity(FOLDERS.len());
    for name in FOLDERS {
        if let Some(folder) = content_folder(data_dir, profile_id, name)? {
            folders.push((folder, name));
        }
    }
    let mut state_files = Vec::new();
    if let Some(folder) = content_folder(data_dir, profile_id, GAME_STATE_FOLDER)? {
        for name in [ACTIVE_PACKS_FILE, OPTIONS_FILE] {
            let file = folder.join(name);
            match fs::symlink_metadata(&file) {
                Ok(_) => state_files.push((file, name)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(read_error(error)),
            }
        }
    }
    if folders.is_empty() && state_files.is_empty() {
        return Ok(None);
    }

    let temp = archive::copy_folder(data_dir).map_err(write_error)?;
    let [games, com_mojang] = GAME_DATA_PATH;
    let mut source = Source {
        game_data: paths::profile_data_dir(data_dir, profile_id)
            .join(games)
            .join(com_mojang),
        seen: Vec::new(),
        reached,
    };
    let game_data = temp.path().join(COPIED).join(games).join(com_mojang);
    fs::create_dir_all(&game_data).map_err(write_error)?;
    for (folder, name) in folders {
        source.copy_folder(folder, game_data.join(name))?;
    }
    let state = game_data.join(GAME_STATE_FOLDER);
    if !state_files.is_empty() {
        fs::create_dir(&state).map_err(write_error)?;
    }
    for (file, name) in state_files {
        let copy = state.join(name);
        if name == OPTIONS_FILE {
            source.copy_options(&file, &copy)?;
        } else {
            source.copy_file(&file, &copy)?;
        }
    }
    (source.reached)(Step::AllCopied);
    source.check_unchanged()?;
    Ok(Some(Copied(temp)))
}

/// Frees the place of the data folder of `profile_id`, a profile that is about to be made, by renaming what is there to
/// `profile-data/aside-<profile id>-<random>`. It belongs to no profile, but can hold worlds and an Xbox sign-in, so it
/// is neither removed nor shown in the new one. A duplicate that was killed right before it wrote its profile leaves
/// such a folder.
///
/// `false` when it cannot be renamed, a locked folder say: then no new profile may have this id. An error when what is
/// there cannot be told, which is so for every id.
pub(crate) fn free_place(data_dir: &Path, profile_id: &str) -> io::Result<bool> {
    let folder = paths::profile_data_dir(data_dir, profile_id);
    loop {
        match fs::symlink_metadata(&folder) {
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(true);
            }
            Err(error) => return Err(error),
        }
        let aside =
            folder.with_file_name(format!("aside-{profile_id}-{:016x}", archive::random()?));
        match renameat_with(CWD, &folder, CWD, aside, RenameFlags::NOREPLACE) {
            Ok(()) => return Ok(true),
            Err(Errno::NOENT | Errno::EXIST) => {}
            Err(_) => return Ok(false),
        }
    }
}

/// The profile being copied from, and what was read of it.
struct Source<'a> {
    game_data: PathBuf,
    seen: Vec<(PathBuf, Stamp)>,
    reached: &'a mut dyn FnMut(Step),
}

/// What tells a file or folder from another one at its path, and from itself once written to. The kernel sets the
/// change time, so it moves even when a writer puts the modification time back.
#[derive(PartialEq, Eq)]
struct Stamp {
    id: (u64, u64),
    len: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl From<&Metadata> for Stamp {
    fn from(meta: &Metadata) -> Self {
        Self {
            id: (meta.dev(), meta.ino()),
            len: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

impl Source<'_> {
    /// Copies the folder `from` with all it holds to `to`, which does not exist.
    fn copy_folder(&mut self, from: PathBuf, to: PathBuf) -> Result<(), CopyError> {
        let mut waiting = vec![(from, to)];
        while let Some((from, to)) = waiting.pop() {
            let meta = fs::symlink_metadata(&from).map_err(read_error)?;
            if !meta.is_dir() {
                return Err(self.uncopyable(&from));
            }
            self.seen.push((from.clone(), Stamp::from(&meta)));
            fs::create_dir(&to).map_err(write_error)?;
            for entry in fs::read_dir(&from).map_err(read_error)? {
                let entry = entry.map_err(read_error)?;
                let (path, copy) = (entry.path(), to.join(entry.file_name()));
                if entry.file_type().map_err(read_error)?.is_dir() {
                    waiting.push((path, copy));
                } else {
                    self.copy_file(&path, &copy)?;
                }
            }
        }
        Ok(())
    }

    /// Copies the file `from` to `to` with its times, which a world's place in the listing comes from.
    fn copy_file(&mut self, from: &Path, to: &Path) -> Result<(), CopyError> {
        let (file, meta) = self.open(from)?;
        // A clone has the flags of its source, and a locked one could not be removed with a copy that fails.
        let cloned = if meta.st_flags() & LOCKED == 0 {
            fclonefileat(&file, CWD, to, CloneFlags::empty())
        } else {
            Err(Errno::NOTSUP)
        };
        match cloned {
            Ok(()) => {}
            // `NOTSUP` and `XDEV` also come from a volume that is not APFS.
            Err(Errno::NOTSUP | Errno::XDEV) => write_copy(file, &meta, to).map_err(write_error)?,
            Err(errno) => return Err(write_error(errno.into())),
        }
        (self.reached)(Step::FileCopied);
        Ok(())
    }

    fn copy_options(&mut self, from: &Path, to: &Path) -> Result<(), CopyError> {
        let (mut file, _) = self.open(from)?;
        let mut options = Vec::new();
        file.read_to_end(&mut options).map_err(read_error)?;
        let mut copy = File::create_new(to).map_err(write_error)?;
        copy.write_all(&without_account(&options))
            .and_then(|()| copy.sync_all())
            .map_err(write_error)?;
        (self.reached)(Step::FileCopied);
        Ok(())
    }

    /// The regular file at `path`, open, and its metadata.
    fn open(&mut self, path: &Path) -> Result<(File, Metadata), CopyError> {
        // Looked at before the open, which fails on a link or a socket with an error that does not tell which it is.
        if !fs::symlink_metadata(path).map_err(read_error)?.is_file() {
            return Err(self.uncopyable(path));
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
            .open(path)
            .map_err(read_error)?;
        let meta = file.metadata().map_err(read_error)?;
        if !meta.is_file() {
            return Err(self.uncopyable(path));
        }
        self.seen.push((path.to_path_buf(), Stamp::from(&meta)));
        Ok((file, meta))
    }

    fn check_unchanged(&self) -> Result<(), CopyError> {
        for (path, stamp) in &self.seen {
            let meta = fs::symlink_metadata(path).map_err(read_error)?;
            if Stamp::from(&meta) != *stamp {
                return Err(CopyError::Changed);
            }
        }
        Ok(())
    }

    fn uncopyable(&self, path: &Path) -> CopyError {
        let item = path.strip_prefix(&self.game_data).unwrap_or(path);
        CopyError::Uncopyable {
            item: item.to_string_lossy().into_owned(),
        }
    }
}

/// Writes what `file` holds to a new file at `to`, with the permissions and modification time in `meta`.
fn write_copy(mut file: File, meta: &Metadata, to: &Path) -> io::Result<()> {
    let mut copy = File::create_new(to)?;
    io::copy(&mut file, &mut copy)?;
    copy.set_times(FileTimes::new().set_modified(meta.modified()?))?;
    copy.set_permissions(meta.permissions())?;
    // The profile is written after this, and must not outlive a power cut that its worlds do not.
    copy.sync_all()
}

/// `options` without the lines of [`ACCOUNT_OPTIONS`], every other byte as it is.
fn without_account(options: &[u8]) -> Vec<u8> {
    options
        .split_inclusive(|&byte| byte == b'\n')
        .filter(|line| {
            let key = line.split(|&byte| byte == b':').next().unwrap_or_default();
            !ACCOUNT_OPTIONS.contains(&key.trim_ascii())
        })
        .collect::<Vec<_>>()
        .concat()
}

/// Something listed or read before that is not there is a change, not a failed read.
fn read_error(error: io::Error) -> CopyError {
    match error.kind() {
        io::ErrorKind::NotFound => CopyError::Changed,
        _ => CopyError::Content(ContentError::Read(error)),
    }
}

fn write_error(error: io::Error) -> CopyError {
    CopyError::Content(ContentError::Write(error))
}

/// Why a profile's content was not copied. No copy is left. Holds no path but `item`.
#[derive(Debug)]
pub enum CopyError {
    /// [`ContentError::LinkedFolder`], [`ContentError::Read`] or [`ContentError::Write`].
    Content(ContentError),
    /// A symbolic link, or something else that is neither a file nor a folder.
    Uncopyable {
        /// Its path in the profile's `com.mojang` folder.
        item: String,
    },
    /// A file or folder changed while it was copied.
    Changed,
}

impl fmt::Display for CopyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Content(error) => write!(f, "{error}"),
            Self::Uncopyable { item } => write!(
                f,
                "{item:?} in the profile's game data is a symbolic link, or neither a file nor a folder; bmac cannot \
                 copy it"
            ),
            Self::Changed => f.write_str(
                "the profile's game data changed while it was being copied; try again once nothing else uses it",
            ),
        }
    }
}

impl std::error::Error for CopyError {}

impl From<ContentError> for CopyError {
    fn from(error: ContentError) -> Self {
        Self::Content(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lines_about_an_account_leave_the_options() {
        let options = b"mp_username:Steve\nlast_xuid:1\nlast_xuid_x:2\r\ngfx_gamma:0.5:x\niap_owning_account:3\n\n\xffodd\n\
            last_minecraft_id:4\n last_title_account_id : 5\ngame_haseverloggedintoxbl:1\n\
            game_haschosennottosignintoxbl:0\nxbl_use_remote_connect:1\nnumber_of_owned_realms:1\n\
            number_of_friends_realms:2\nlast";
        assert_eq!(
            without_account(options),
            b"mp_username:Steve\nlast_xuid_x:2\r\ngfx_gamma:0.5:x\n\n\xffodd\nxbl_use_remote_connect:1\nlast"
        );
    }

    /// The way taken for a locked file, and on a volume that is not APFS.
    #[test]
    fn a_written_copy_has_the_bytes_the_mode_and_the_time_and_replaces_nothing() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, UNIX_EPOCH};

        let folder = std::env::temp_dir().join(format!("bmac-write-copy-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (from, to) = (folder.join("from"), folder.join("to"));
        let bytes: Vec<u8> = (0..300_000u32).map(|n| (n % 251) as u8).collect();
        fs::write(&from, &bytes).unwrap();
        let played = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let file = File::open(&from).unwrap();
        file.set_modified(played).unwrap();
        file.set_permissions(fs::Permissions::from_mode(0o640))
            .unwrap();
        let meta = file.metadata().unwrap();

        write_copy(file, &meta, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), bytes);
        let copied = fs::metadata(&to).unwrap();
        assert_eq!(copied.modified().unwrap(), played);
        assert_eq!(copied.mode() & 0o777, 0o640);
        let again = write_copy(File::open(&from).unwrap(), &meta, &to).unwrap_err();
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        fs::remove_dir_all(&folder).unwrap();
    }
}
