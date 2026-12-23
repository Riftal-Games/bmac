//! Where bmac keeps its files.
//!
//! bmac has its own data folder. It never writes to upstream's `~/Library/Application Support/mcpelauncher`.
//! The override is honoured only in debug builds, as with [`crate::endpoints`]: a release build always uses the
//! real folder, whatever its environment says.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

/// Debug builds only: replaces the data folder. Tests and E2E runs point it at a temp dir.
pub const DATA_DIR_ENV: &str = "BMAC_DATA_DIR";

/// The data folder's location under the home folder.
pub const DEFAULT_DATA_DIR: &str = "Library/Application Support/bmac";

/// The folder under the data folder that holds one folder per extracted game version.
pub const VERSIONS_DIR: &str = "versions";

/// The folder under the data folder that holds one folder of game logs per profile.
pub const LOGS_DIR: &str = "logs";

/// The folder under the data folder that holds one game data folder per profile, its worlds and packs inside.
pub const PROFILE_DATA_DIR: &str = "profile-data";

/// The folder under the data folder that holds one folder of the game's cache per profile.
pub const GAME_CACHE_DIR: &str = "game-cache";

/// The folders under the data folder that each hold one folder per profile, named by its id: everything bmac keeps for
/// a profile on disk, besides its entry in the profiles file. The one with its worlds is first.
pub const PROFILE_FOLDERS: [&str; 3] = [PROFILE_DATA_DIR, LOGS_DIR, GAME_CACHE_DIR];

const ALLOW_OVERRIDE: bool = cfg!(debug_assertions);

/// `$BMAC_DATA_DIR` when set in a debug build, else `~/Library/Application Support/bmac`.
pub fn data_dir() -> Result<PathBuf, PathsError> {
    data_dir_from(
        std::env::var_os(DATA_DIR_ENV),
        std::env::var_os("HOME"),
        ALLOW_OVERRIDE,
    )
}

/// [`data_dir`] with the environment values passed in. An empty value counts as unset. Takes `allow_override`
/// as a value so that debug-build tests, the ones the gate runs, can check the release behaviour too.
fn data_dir_from(
    override_dir: Option<OsString>,
    home: Option<OsString>,
    allow_override: bool,
) -> Result<PathBuf, PathsError> {
    if let Some(dir) = override_dir.filter(|dir| allow_override && !dir.is_empty()) {
        let dir = PathBuf::from(dir);
        // A relative path would move with the working directory, so two runs could see two data folders.
        if !dir.is_absolute() {
            return Err(PathsError::RelativeOverride);
        }
        // A trailing `/` or `/.` makes the system follow a link at the folder, which would hide it from the checks
        // that refuse a linked data folder. `components` drops both.
        return Ok(dir.components().collect());
    }
    let home = home
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or(PathsError::NoHome)?;
    if !home.is_absolute() {
        return Err(PathsError::RelativeHome);
    }
    Ok(home.join(DEFAULT_DATA_DIR))
}

/// `<data dir>/versions`.
pub fn versions_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(VERSIONS_DIR)
}

/// `<data dir>/logs`.
pub fn logs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(LOGS_DIR)
}

/// `<data dir>/profile-data/<profile id>`: the game's data folder for one profile, passed to the client as `-dd`.
pub fn profile_data_dir(data_dir: &Path, profile_id: &str) -> PathBuf {
    data_dir.join(PROFILE_DATA_DIR).join(profile_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathsError {
    RelativeOverride,
    NoHome,
    RelativeHome,
}

impl fmt::Display for PathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RelativeOverride => write!(f, "{DATA_DIR_ENV} must be an absolute path"),
            Self::NoHome => f.write_str("HOME is not set, so bmac cannot find its data folder"),
            Self::RelativeHome => f.write_str("HOME is not an absolute path"),
        }
    }
}

impl std::error::Error for PathsError {}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/Users/someone";
    const DEFAULT: &str = "/Users/someone/Library/Application Support/bmac";

    fn os(value: &str) -> Option<OsString> {
        Some(OsString::from(value))
    }

    #[test]
    fn data_dir_is_bmacs_own_folder_under_application_support() {
        for allow in [true, false] {
            assert_eq!(
                data_dir_from(None, os(HOME), allow),
                Ok(PathBuf::from(DEFAULT))
            );
            assert_eq!(
                data_dir_from(os(""), os(HOME), allow),
                Ok(PathBuf::from(DEFAULT))
            );
        }
    }

    #[test]
    fn data_dir_override_applies_when_allowed() {
        assert_eq!(
            data_dir_from(os("/tmp/bmac-test"), os(HOME), true),
            Ok(PathBuf::from("/tmp/bmac-test"))
        );
        assert_eq!(
            data_dir_from(os("bmac-data"), os(HOME), true),
            Err(PathsError::RelativeOverride)
        );
    }

    #[test]
    fn data_dir_override_loses_a_trailing_slash_or_dot() {
        for (dir, expected) in [
            ("/tmp/bmac-test/", "/tmp/bmac-test"),
            ("/tmp/bmac-test//", "/tmp/bmac-test"),
            ("/tmp/bmac-test/.", "/tmp/bmac-test"),
            ("/tmp/bmac-test/./", "/tmp/bmac-test"),
            ("/tmp/link/../bmac-test", "/tmp/link/../bmac-test"),
            ("/", "/"),
        ] {
            // Compared as text: two paths that differ only in a trailing slash are equal.
            let path = data_dir_from(os(dir), os(HOME), true).unwrap();
            assert_eq!(path.as_os_str(), expected, "{dir}");
        }
    }

    #[test]
    fn data_dir_override_is_ignored_when_not_allowed() {
        for dir in ["/tmp/bmac-test", "bmac-data"] {
            assert_eq!(
                data_dir_from(os(dir), os(HOME), false),
                Ok(PathBuf::from(DEFAULT))
            );
        }
    }

    #[test]
    fn profile_data_dir_is_one_folder_per_profile_under_profile_data() {
        assert_eq!(
            profile_data_dir(Path::new("/data"), "p2"),
            PathBuf::from("/data/profile-data/p2")
        );
    }

    #[test]
    fn the_folder_with_the_worlds_is_the_first_of_the_profiles_folders() {
        assert_eq!(PROFILE_FOLDERS, ["profile-data", "logs", "game-cache"]);
    }

    #[test]
    fn data_dir_without_an_absolute_home_is_an_error() {
        assert_eq!(data_dir_from(None, None, true), Err(PathsError::NoHome));
        assert_eq!(data_dir_from(None, os(""), true), Err(PathsError::NoHome));
        assert_eq!(
            data_dir_from(None, os("home"), true),
            Err(PathsError::RelativeHome)
        );
    }

    /// `std::env::set_var` is unsafe in edition 2024 and the workspace forbids unsafe code, so this test runs
    /// itself again as a child process with the variable set, and the child checks `data_dir()`.
    #[cfg(debug_assertions)]
    #[test]
    fn data_dir_reads_bmac_data_dir_from_the_environment_in_debug_builds() {
        const CHILD: &str = "BMAC_PATHS_TEST_CHILD";
        const EXPECTED: &str = "/tmp/bmac-paths-test";
        if std::env::var_os(CHILD).is_some() {
            assert_eq!(data_dir(), Ok(PathBuf::from(EXPECTED)));
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "paths::tests::data_dir_reads_bmac_data_dir_from_the_environment_in_debug_builds",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env(DATA_DIR_ENV, EXPECTED)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{stdout}");
        assert!(
            stdout.contains("1 passed"),
            "the child ran no test: {stdout}"
        );
    }
}
