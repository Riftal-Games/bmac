//! The helper app bundle the game runs from, so that macOS names it "bmac".
//!
//! macOS takes the menu bar title, the Dock tile and the Cmd+Tab entry from the bundle that holds the running
//! executable. The engine's client is a bare binary, so it would show as "mcpelauncher-client" with a generic icon.
//! [`ensure`] keeps `<data dir>/game-app.noindex/bmac.app` with bmac's name and icon, and its
//! `Contents/MacOS/bmac` is a symbolic link to the client.
//!
//! The client resolves its own path with `realpath` before it looks for `../Frameworks/mvk-angle`, its data files
//! and the sign-in helper, so through a link its libraries stay where the engine build put them and nothing is
//! copied. For the same reason the helper belongs beside the real client, not in the bundle, and [`ensure`] refuses
//! a client that has none there.
//!
//! Start [`GameBundle::executable`] directly. `/usr/bin/open` goes through a protected binary, which drops the
//! `DYLD_*` variables the client may need.

#[cfg(test)]
mod tests;

use std::fmt;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The folder under the data folder that holds the bundle. Spotlight skips folders ending in `.noindex`, so the
/// helper is not offered as an app the user could open on its own.
pub const PARENT_DIR: &str = "game-app.noindex";

/// The bundle's folder name, which is also the name macOS falls back to.
pub const BUNDLE_DIR: &str = "bmac.app";

/// The name shown in the menu bar, the Dock and Cmd+Tab. Fixed, whatever the profile is called (T-049, decided).
pub const APP_NAME: &str = "bmac";

/// `CFBundleExecutable`, the file in `Contents/MacOS`. Also the process name `ps` shows.
pub const EXECUTABLE: &str = "bmac";

/// Distinct from the launcher's own `games.riftal.bmac`, so macOS keeps the two apps apart.
pub const BUNDLE_ID: &str = "games.riftal.bmac.game";

const ICON_FILE: &str = "bmac.icns";

/// The program the client starts for the Microsoft sign-in page, built from `crates/signin-window`. Engine builds
/// are configured with `XAL_WEBVIEW_QT_PATH=.`, so the client looks for it first in the folder of its own resolved
/// path, then on `PATH` (docs/upstream/xbox-sign-in.md).
pub const SIGN_IN_HELPER: &str = "mcpelauncher-webview";

/// bmac's icon, the one the launcher app ships with.
pub const ICON: &[u8] = include_bytes!("../../../../src-tauri/icons/icon.icns");

/// `<data dir>/game-app.noindex/bmac.app`.
pub fn bundle_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(PARENT_DIR).join(BUNDLE_DIR)
}

/// The bundle as [`ensure`] left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBundle {
    app: PathBuf,
    sign_in_helper: PathBuf,
    refreshed: bool,
}

impl GameBundle {
    /// The `bmac.app` folder.
    pub fn app(&self) -> &Path {
        &self.app
    }

    /// The file to start: `Contents/MacOS/bmac`, the link to the client.
    pub fn executable(&self) -> PathBuf {
        self.app.join("Contents/MacOS").join(EXECUTABLE)
    }

    /// The sign-in helper the client finds, beside the real client binary.
    pub fn sign_in_helper(&self) -> &Path {
        &self.sign_in_helper
    }

    /// Whether [`ensure`] wrote anything.
    pub fn refreshed(&self) -> bool {
        self.refreshed
    }
}

/// The parts of the bundle [`ensure`] writes, each one only when it differs from what is on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    InfoPlist,
    Icon,
    Executable,
}

impl Part {
    /// Where the part lives in the bundle at `app`.
    pub fn path(self, app: &Path) -> PathBuf {
        match self {
            Self::InfoPlist => app.join("Contents/Info.plist"),
            Self::Icon => app.join("Contents/Resources").join(ICON_FILE),
            Self::Executable => app.join("Contents/MacOS").join(EXECUTABLE),
        }
    }
}

/// Builds the bundle for the engine build whose client binary is `client`, or refreshes the parts that are out of
/// date: the link when the client path changed, the icon when `icon` differs, `Info.plist` when its text differs.
/// The client must have [`SIGN_IN_HELPER`] beside it, or nothing is written.
/// A bundle that is already up to date is left untouched. Each part is written to a temporary name and renamed
/// into place, so a game already running from the bundle never sees a half-written file.
pub fn ensure(data_dir: &Path, client: &Path, icon: &[u8]) -> Result<GameBundle, GameBundleError> {
    let client = check_client(client)?;
    let sign_in_helper = check_sign_in_helper(&client)?;
    let app = bundle_dir(data_dir);
    let plist = info_plist(crate::app_version());
    let stale = stale_parts(&app, &client, plist.as_bytes(), icon);
    for &part in &stale {
        let path = part.path(&app);
        let written = match part {
            Part::InfoPlist => replace(&path, |tmp| fs::write(tmp, plist.as_bytes())),
            Part::Icon => replace(&path, |tmp| fs::write(tmp, icon)),
            Part::Executable => replace(&path, |tmp| symlink(&client, tmp)),
        };
        written.map_err(|source| GameBundleError::Write { path, source })?;
    }
    Ok(GameBundle {
        app,
        sign_in_helper,
        refreshed: !stale.is_empty(),
    })
}

/// The refresh rule: which parts of the bundle at `app` differ from a link to `client`, `plist` and `icon`. A part
/// that is missing or cannot be read counts as different.
pub fn stale_parts(app: &Path, client: &Path, plist: &[u8], icon: &[u8]) -> Vec<Part> {
    let current = |part: Part| match part {
        Part::Executable => fs::read_link(part.path(app))
            .ok()
            .map(|target| target.into_os_string().into_vec()),
        _ => fs::read(part.path(app)).ok(),
    };
    let wanted = [
        (Part::InfoPlist, plist),
        (Part::Icon, icon),
        (Part::Executable, client.as_os_str().as_bytes()),
    ];
    wanted
        .into_iter()
        .filter(|(part, bytes)| current(*part).as_deref() != Some(*bytes))
        .map(|(part, _)| part)
        .collect()
}

/// The bundle's `Info.plist`. `version` is the launcher's, so an upgrade rewrites the file.
pub fn info_plist(version: &str) -> String {
    let strings = [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleDisplayName", APP_NAME),
        ("CFBundleExecutable", EXECUTABLE),
        ("CFBundleIconFile", ICON_FILE),
        ("CFBundleIdentifier", BUNDLE_ID),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", APP_NAME),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
    ];
    let mut text = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" ",
        "\"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\">\n<dict>\n",
    ));
    for (key, value) in strings {
        text.push_str(&format!(
            "\t<key>{key}</key>\n\t<string>{}</string>\n",
            xml_escape(value)
        ));
    }
    text.push_str("\t<key>NSHighResolutionCapable</key>\n\t<true/>\n</dict>\n</plist>\n");
    text
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The client as an absolute path with links resolved, after checking it is an executable file.
fn check_client(client: &Path) -> Result<PathBuf, GameBundleError> {
    let unusable = |source: io::Error| match source.kind() {
        io::ErrorKind::NotFound => GameBundleError::ClientNotFound(client.to_path_buf()),
        _ => GameBundleError::ClientUnreadable {
            path: client.to_path_buf(),
            source,
        },
    };
    let resolved = fs::canonicalize(client).map_err(unusable)?;
    let metadata = fs::metadata(&resolved).map_err(unusable)?;
    if !metadata.is_file() {
        return Err(GameBundleError::ClientNotAFile(client.to_path_buf()));
    }
    if metadata.permissions().mode() & 0o111 == 0 {
        return Err(GameBundleError::ClientNotExecutable(client.to_path_buf()));
    }
    Ok(resolved)
}

/// The sign-in helper beside the resolved `client`, after checking it is an executable file. Without it the game's
/// "Sign in" fails with a bare error code, so a missing helper is caught here rather than in the game.
fn check_sign_in_helper(client: &Path) -> Result<PathBuf, GameBundleError> {
    let helper = client.with_file_name(SIGN_IN_HELPER);
    let metadata = fs::metadata(&helper).map_err(|source| match source.kind() {
        io::ErrorKind::NotFound => GameBundleError::SignInHelperMissing(helper.clone()),
        _ => GameBundleError::SignInHelperUnreadable {
            path: helper.clone(),
            source,
        },
    })?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err(GameBundleError::SignInHelperNotExecutable(helper));
    }
    Ok(helper)
}

/// Numbers the temporary files of one process, so two threads writing the same part never share one.
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes `path` through a temporary sibling and a rename.
fn replace(path: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let tmp = parent.join(format!(
        ".{}.tmp-{}-{}",
        name.to_string_lossy(),
        std::process::id(),
        TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    match fs::symlink_metadata(&tmp) {
        Ok(_) => fs::remove_file(&tmp)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    write(&tmp)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

#[derive(Debug)]
pub enum GameBundleError {
    ClientNotFound(PathBuf),
    ClientNotAFile(PathBuf),
    ClientNotExecutable(PathBuf),
    ClientUnreadable {
        path: PathBuf,
        source: io::Error,
    },
    /// No sign-in helper beside the client; the path is where it belongs.
    SignInHelperMissing(PathBuf),
    SignInHelperNotExecutable(PathBuf),
    SignInHelperUnreadable {
        path: PathBuf,
        source: io::Error,
    },
    Write {
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for GameBundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClientNotFound(path) => write!(f, "no game client at {}", path.display()),
            Self::ClientNotAFile(path) => {
                write!(f, "the game client {} is not a file", path.display())
            }
            Self::ClientNotExecutable(path) => {
                write!(f, "the game client {} is not executable", path.display())
            }
            Self::ClientUnreadable { path, source } => {
                write!(
                    f,
                    "could not read the game client {}: {source}",
                    path.display()
                )
            }
            Self::SignInHelperMissing(path) => write!(
                f,
                "no sign-in window at {}; scripts/fetch-core.sh puts it beside the game client",
                path.display()
            ),
            Self::SignInHelperNotExecutable(path) => write!(
                f,
                "the sign-in window {} is not an executable file",
                path.display()
            ),
            Self::SignInHelperUnreadable { path, source } => write!(
                f,
                "could not read the sign-in window {}: {source}",
                path.display()
            ),
            Self::Write { path, source } => {
                write!(f, "could not write {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for GameBundleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ClientUnreadable { source, .. }
            | Self::SignInHelperUnreadable { source, .. }
            | Self::Write { source, .. } => Some(source),
            _ => None,
        }
    }
}
