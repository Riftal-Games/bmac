//! Starting a profile's game on the pinned engine.
//!
//! [`plan`] reads the profile, checks that the game version, its launch recipe, the engine build and the launch
//! files are all there, the launch files being the builds the recipe expects ([`recipe`]), and works out the
//! executable, arguments, environment and working directory. It writes nothing, so `bmac launch --dry-run` can print
//! it. [`check`] is [`plan`] refused also while a game runs: the answer to whether Play can start the game now.
//! [`prepare`] then lays out what the client needs on disk, [`open_log`] creates the launch's log, and
//! [`Launch::command`] is the process to start, its output opened onto that log, which [`Game::start`] starts and
//! [`Game::stop`] stops. [`Game::wait_following`] hands each line of the log on as the game writes it.
//!
//! One game runs at a time across every bmac process ([`running`]): a launch takes a [`Claim`] before
//! [`prepare`], and [`Claim::start`] starts the game and records it as [`Playing`]. [`stop_running`] stops it from
//! any bmac process.
//!
//! [`begin`] runs that sequence, check to start, for `bmac launch` and the app alike; each adds its own [`Steps`]
//! between the steps. The check comes before the claim, and a delete or a change of the profile, or a delete of its
//! version, can come between the two, so [`begin`] looks again once it has the claim. A delete with data and a delete
//! of a version hold the claim themselves, so neither can come after that look.
//!
//! The client is started through the helper bundle ([`gamebundle`]), so macOS shows it as "bmac". It gets:
//!
//! - `-dg`: a run folder, `<data dir>/game-run/<version>/`, rebuilt from links on each launch. The downloaded
//!   version folder is never changed; where a recipe swaps one of the game's libraries, only the run folder's link
//!   points elsewhere.
//! - `-dd` and `-dc`: per-profile folders, as each profile has its own worlds (ADR-008). The data folder is also the
//!   working directory, never a game folder, which the client would take as its data folder.
//! - stdout and stderr opened onto `<data dir>/logs/<profile id>/<UTC stamp>.log` ([`GameLog`]).
//! - `XDG_DATA_HOME` and `XDG_CACHE_HOME` under bmac's data folder. Without them the client puts its `file_handler`
//!   socket in upstream's `~/Library/Application Support/mcpelauncher` even with `-dd` (ADR-001).
//!
//! For game 1.26.10 and later the client looks for `../Frameworks/mvk-angle` beside its resolved path and sets the
//! graphics variables itself, so [`prepare`] links that folder to `<data dir>/launch-files/mvk-angle`, and the
//! launch removes `ANGLE_DEFAULT_PLATFORM` and every `DYLD_*` variable from the client's environment. `bmac launch-files
//! fetch` ([`crate::launch_files`]) places the launch files (ADR-015).
//!
//! A debug build with `$BMAC_GAME_CLIENT` set starts that program instead, a stand-in client such as
//! `examples/fake_game.rs`, so tests can run a launch without the game. It gets the same arguments, environment,
//! log and running-game record; [`plan`] then asks only for an installed version, and [`prepare`] leaves the engine
//! and the helper bundle alone. With `$BMAC_STAND_IN_CHECKS_FILES` set to `1` as well, [`plan`] also checks the
//! launch files of a version with a recipe, so tests see the refusals a player would. The stand-in's argv[0] is the
//! helper bundle's executable, which the running-game record checks. It must be a compiled program: for a `#!` script
//! the kernel puts the interpreter's path in argv[0], so its game would never read as running.

mod game;
mod input_socket;
mod log;
mod recipe;
mod running;
#[cfg(test)]
mod tests;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

pub use game::{Crash, Game, INCOMPATIBLE_EXIT, Outcome, STOP_GRACE};
pub use input_socket::{InputSocket, InputSocketError};
pub use log::{FOLLOW_POLL, GameLog, KEEP_LOGS, follow};
pub(crate) use recipe::sha256_hex;
pub use recipe::versions as recipe_versions;
pub use recipe::{HashedFile, LAUNCH_HASHES_ENV, Role, SubstituteFile};
pub(crate) use running::running_now;
pub use running::{
    Claim, Playing, RUNNING_FILE, RunningGame, STOP_FILE, STOP_SLACK, claim, claim_waiting,
    running, stop_running,
};

use crate::gamebundle::{self, GameBundleError};
use crate::installed::{self, InstalledError};
use crate::paths;
use crate::profiles::{self, PROFILES_FILE, Profile, ProfileError};

/// Debug builds only: replaces the engine cache folder, as `scripts/fetch-core.sh` honours it.
pub const CORE_CACHE_ENV: &str = "BMAC_CORE_CACHE";

/// Debug builds only: the absolute path of a compiled program, not a script, a launch starts in place of the
/// engine's client.
pub const GAME_CLIENT_ENV: &str = "BMAC_GAME_CLIENT";

/// Debug builds only: `1` makes a launch of [`GAME_CLIENT_ENV`]'s program check the launch files too. Without that
/// program, or with any other value, it does nothing.
pub const STAND_IN_CHECKS_FILES_ENV: &str = "BMAC_STAND_IN_CHECKS_FILES";

/// The engine cache's location under the home folder; `scripts/fetch-core.sh` builds into it.
pub const DEFAULT_CORE_CACHE: &str = "Library/Caches/bmac/core";

/// Under one engine build's folder: written once the build finished.
pub const BUILT_MARKER: &str = ".built";

/// Under one engine build's folder: the client binary.
pub const CLIENT: &str = "build/mcpelauncher-client/mcpelauncher-client";

/// Under one engine build's folder: where the client looks for the graphics set for game 1.26.10 and later.
pub const ANGLE_LINK: &str = "build/Frameworks/mvk-angle";

/// The folder under the data folder that holds the files a launch needs beyond the engine and the game (ADR-015).
pub const LAUNCH_FILES_DIR: &str = "launch-files";

/// The launch files every recipe needs, relative to [`LAUNCH_FILES_DIR`].
pub const REQUIRED_LAUNCH_FILES: [&str; 6] = [
    "mvk-angle/libEGL.dylib",
    "mvk-angle/libGLESv2.dylib",
    "mvk-angle/libMoltenVK.dylib",
    "mvk-angle/MoltenVK_icd.json",
    "mods/libmcpelauncher-updates.so",
    "mods/patches/libPlayFabMultiplayer.so",
];

/// Under [`LAUNCH_FILES_DIR`]: a folder per game version, holding the libraries a recipe takes from that version in
/// place of the game's own. Not in a version folder, which an incomplete version would be deleted with (ADR-015
/// decision 4), and not under `mods/`, which the client's mod loader reads.
pub const SUBSTITUTES_DIR: &str = "substitutes";

/// The mod copies the libraries in this folder into the game folder for 1.26.0.x. The run folder holds links into
/// the downloaded version, so a copy there would land in the version folder, which bmac never changes (S-15).
pub const STRAY_PATCHES: &str = "mods/patches/v1.26.0.2";

/// macOS keeps a Unix socket path in 104 bytes, the last one a NUL.
pub const SOCKET_PATH_MAX: usize = 103;

/// Folders under the data folder.
pub(crate) const RUN_DIR: &str = "game-run";
const XDG_DATA: &str = "game-xdg/data";
const XDG_CACHE: &str = "game-xdg/cache";

/// The game library folder for arm64, the only ABI the client loads on this Mac.
const ABI_DIR: &str = "lib/arm64-v8a";

/// Every variable with this prefix is removed: the client is not a protected binary, so dyld would honour any of
/// them, and a library path or inserted library left in the launcher's shell would change what the game loads.
const DYLD_PREFIX: &str = "DYLD_";

/// Removed besides the `DYLD_*` variables, which older launch recipes set. The client sets it itself.
const ANGLE_PLATFORM: &str = "ANGLE_DEFAULT_PLATFORM";

/// The size a game window opens at when its profile has none, in points.
const WINDOW_WIDTH: u32 = 1280;
const WINDOW_HEIGHT: u32 = 720;

const ALLOW_OVERRIDE: bool = cfg!(debug_assertions);

const CORE_LOCK: &str = include_str!("../../../../core.lock");

/// The engine commit `core.lock` pins, read at compile time.
pub fn core_commit() -> &'static str {
    CORE_LOCK
        .lines()
        .find_map(|line| line.strip_prefix("commit="))
        .map(str::trim)
        .unwrap_or("")
}

/// `$BMAC_CORE_CACHE` when set in a debug build, else `~/Library/Caches/bmac/core`.
pub fn core_cache_dir() -> Result<PathBuf, LaunchError> {
    core_cache_from(
        std::env::var_os(CORE_CACHE_ENV),
        std::env::var_os("HOME"),
        ALLOW_OVERRIDE,
    )
}

fn core_cache_from(
    override_dir: Option<OsString>,
    home: Option<OsString>,
    allow_override: bool,
) -> Result<PathBuf, LaunchError> {
    if let Some(dir) = override_dir.filter(|dir| allow_override && !dir.is_empty()) {
        let dir = PathBuf::from(dir);
        if !dir.is_absolute() {
            return Err(LaunchError::RelativeCoreCache);
        }
        return Ok(dir);
    }
    home.filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join(DEFAULT_CORE_CACHE))
        .ok_or(LaunchError::NoHome)
}

/// The folder of the pinned engine build: `<core cache>/<commit>`.
pub fn engine_dir() -> Result<PathBuf, LaunchError> {
    Ok(core_cache_dir()?.join(core_commit()))
}

/// The program a launch starts in place of the engine's client, and what [`plan`] checks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StandIn {
    client: PathBuf,
    /// Whether the launch files of a version with a recipe are checked.
    checks_files: bool,
}

/// `$BMAC_GAME_CLIENT` and `$BMAC_STAND_IN_CHECKS_FILES` when the first is set in a debug build.
fn stand_in() -> Result<Option<StandIn>, LaunchError> {
    stand_in_from(
        std::env::var_os(GAME_CLIENT_ENV),
        std::env::var_os(STAND_IN_CHECKS_FILES_ENV),
        ALLOW_OVERRIDE,
    )
}

fn stand_in_from(
    value: Option<OsString>,
    checks_files: Option<OsString>,
    allow_override: bool,
) -> Result<Option<StandIn>, LaunchError> {
    let Some(value) = value.filter(|value| allow_override && !value.is_empty()) else {
        return Ok(None);
    };
    let client = PathBuf::from(value);
    if !client.is_absolute() {
        return Err(LaunchError::RelativeGameClient);
    }
    Ok(Some(StandIn {
        client,
        checks_files: checks_files.is_some_and(|value| value == "1"),
    }))
}

/// The program a launch starts.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Program {
    /// The engine's client, through the helper bundle, and the graphics link [`prepare`] puts beside it.
    Engine {
        client: PathBuf,
        angle_link: PathBuf,
        angle_target: PathBuf,
    },
    /// Debug builds only: `$BMAC_GAME_CLIENT`, started directly.
    StandIn(PathBuf),
}

/// Everything a launch needs, worked out by [`plan`] without writing anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    data_dir: PathBuf,
    /// The profile as it was when the launch was planned.
    profile: Profile,
    program: Program,
    executable: PathBuf,
    args: Vec<OsString>,
    env: Vec<(&'static str, PathBuf)>,
    working_dir: PathBuf,
    folders: Vec<PathBuf>,
    version_folder: PathBuf,
    run_folder: PathBuf,
    substitutes: Vec<(String, PathBuf)>,
}

impl Launch {
    /// The program the launch starts: the helper bundle's executable, which links to the engine's client, or a
    /// debug build's stand-in.
    pub fn executable(&self) -> &Path {
        match &self.program {
            Program::Engine { .. } => &self.executable,
            Program::StandIn(client) => client,
        }
    }

    pub fn args(&self) -> &[OsString] {
        &self.args
    }

    /// The variables the launch sets, on top of the launcher's own environment.
    pub fn env(&self) -> &[(&'static str, PathBuf)] {
        &self.env
    }

    /// The variables the launch removes from the launcher's environment, as patterns: `DYLD_*` stands for every
    /// variable with that prefix.
    pub fn env_removed(&self) -> [String; 2] {
        [format!("{DYLD_PREFIX}*"), ANGLE_PLATFORM.to_owned()]
    }

    pub fn working_dir(&self) -> &Path {
        &self.working_dir
    }

    /// This launch with the engine's `--input-socket <path>`.
    pub fn with_input_socket(mut self, socket: &InputSocket) -> Self {
        self.args.extend(socket.args());
        self
    }

    /// Whether the profile is still as it was when the launch was planned, with its version installed. Reads no launch
    /// file, so it takes no time a player would notice.
    fn is_current(&self) -> bool {
        installed_profile(&self.data_dir, self.profile.id())
            .is_ok_and(|(profile, _)| profile == self.profile)
    }

    /// The process to start once [`prepare`] has run, its stdout and stderr opened onto `log`.
    pub fn command(&self, log: &GameLog) -> io::Result<Command> {
        let mut command = self.command_from(std::env::vars_os().map(|(name, _)| name));
        log.attach(&mut command)?;
        Ok(command)
    }

    /// [`Launch::command`] for a launcher whose environment holds the variables `inherited`.
    fn command_from(&self, inherited: impl IntoIterator<Item = OsString>) -> Command {
        let mut command = Command::new(self.executable());
        command
            .arg0(&self.executable)
            .args(&self.args)
            .current_dir(&self.working_dir);
        for name in inherited {
            if name.as_encoded_bytes().starts_with(DYLD_PREFIX.as_bytes()) {
                command.env_remove(name);
            }
        }
        command.env_remove(ANGLE_PLATFORM);
        for (name, value) in &self.env {
            command.env(name, value);
        }
        command
    }
}

/// Whether the profile `profile_id`'s game can start now on the engine build in `engine_dir`: the launch to start
/// if so, or the one reason it cannot. A running game, whichever profile it is for, comes first, so a check never
/// reads the launch files while a game runs. Starts nothing; it may remove a stale running-game record.
pub fn check(data_dir: &Path, engine_dir: &Path, profile_id: &str) -> Result<Launch, LaunchError> {
    refuse_while_playing(data_dir)?;
    plan_for(data_dir, engine_dir, profile_id, stand_in()?)
}

#[cfg(test)]
fn check_with(
    data_dir: &Path,
    engine_dir: &Path,
    profile_id: &str,
    recipes: &[recipe::Recipe],
) -> Result<Launch, LaunchError> {
    refuse_while_playing(data_dir)?;
    plan_with(data_dir, engine_dir, profile_id, recipes)
}

/// [`check`] with the stand-in passed in, `None` being the engine's client.
#[cfg(test)]
fn check_for(
    data_dir: &Path,
    engine_dir: &Path,
    profile_id: &str,
    stand_in: Option<StandIn>,
) -> Result<Launch, LaunchError> {
    refuse_while_playing(data_dir)?;
    plan_for(data_dir, engine_dir, profile_id, stand_in)
}

fn refuse_while_playing(data_dir: &Path) -> Result<(), LaunchError> {
    match running(data_dir)? {
        Some(game) => Err(LaunchError::Playing {
            profile: game.profile().to_owned(),
        }),
        None => Ok(()),
    }
}

/// Works out how to start the profile `profile_id` on the engine build in `engine_dir`, refusing with what is
/// missing or not the expected build. Reads only; a data folder without a profiles file is not given one.
pub fn plan(data_dir: &Path, engine_dir: &Path, profile_id: &str) -> Result<Launch, LaunchError> {
    plan_for(data_dir, engine_dir, profile_id, stand_in()?)
}

/// [`plan`] with the stand-in passed in, `None` being the engine's client.
fn plan_for(
    data_dir: &Path,
    engine_dir: &Path,
    profile_id: &str,
    stand_in: Option<StandIn>,
) -> Result<Launch, LaunchError> {
    match stand_in {
        Some(StandIn {
            client,
            checks_files,
        }) => plan_stand_in(data_dir, profile_id, client, || {
            if checks_files {
                recipe::for_this_build()
            } else {
                Ok(Vec::new())
            }
        }),
        None => plan_with(data_dir, engine_dir, profile_id, &recipe::for_this_build()?),
    }
}

/// A launch of `client` in place of the engine's: the version must be installed, and its launch files are checked if
/// the recipes `recipes` gives have one for it. Nothing else is looked at. `recipes` is called once `client` passed
/// its checks, so a bad client is reported before an unusable `$BMAC_LAUNCH_HASHES`.
fn plan_stand_in(
    data_dir: &Path,
    profile_id: &str,
    client: PathBuf,
    recipes: impl FnOnce() -> Result<Vec<recipe::Recipe>, LaunchError>,
) -> Result<Launch, LaunchError> {
    if !is_executable_file(&client) {
        return Err(LaunchError::GameClientNotExecutable);
    }
    if is_script(&client)? {
        return Err(LaunchError::GameClientIsScript);
    }
    let recipes = recipes()?;
    let (profile, version) = installed_profile(data_dir, profile_id)?;
    if let Some(recipe) = recipes.iter().find(|recipe| recipe.version == version) {
        check_launch_files(data_dir, recipe)?;
    }
    Ok(launch_for(
        data_dir,
        &profile,
        &version,
        Program::StandIn(client),
        Vec::new(),
    ))
}

/// The profile `profile_id` and its game version, which must be installed.
fn installed_profile(data_dir: &Path, profile_id: &str) -> Result<(Profile, String), LaunchError> {
    let unknown = || LaunchError::UnknownProfile {
        id: profile_id.to_owned(),
    };
    if fs::symlink_metadata(data_dir.join(PROFILES_FILE)).is_err() {
        return Err(unknown());
    }
    let profile = profiles::list(data_dir)?
        .into_iter()
        .find(|profile| profile.id() == profile_id)
        .ok_or_else(unknown)?;
    let version = profile
        .version()
        .ok_or_else(|| LaunchError::NoVersion {
            name: profile.name().to_owned(),
        })?
        .to_owned();
    let installed = installed::list(data_dir)?;
    if !installed.iter().any(|v| v.name() == version) {
        return Err(LaunchError::NotInstalled { version });
    }
    Ok((profile, version))
}

/// Refuses a launch file of `recipe` that is missing or another build, and a patch folder the mod would copy into
/// the game folder.
fn check_launch_files(data_dir: &Path, recipe: &recipe::Recipe) -> Result<(), LaunchError> {
    recipe::verify(data_dir, recipe)?;
    let stray = data_dir.join(LAUNCH_FILES_DIR).join(STRAY_PATCHES);
    if fs::symlink_metadata(stray).is_ok() {
        return Err(LaunchError::StrayPatches);
    }
    Ok(())
}

fn plan_with(
    data_dir: &Path,
    engine_dir: &Path,
    profile_id: &str,
    recipes: &[recipe::Recipe],
) -> Result<Launch, LaunchError> {
    let (profile, version) = installed_profile(data_dir, profile_id)?;
    let recipe = recipes
        .iter()
        .find(|recipe| recipe.version == version)
        .ok_or_else(|| LaunchError::NoRecipe {
            version: version.clone(),
        })?;

    let client = engine_dir.join(CLIENT);
    let built = engine_dir.join(BUILT_MARKER).is_file() && client.is_file();
    if !built {
        return Err(LaunchError::EngineNotBuilt {
            commit: engine_commit_name(engine_dir),
        });
    }
    // gamebundle::ensure refuses the same client, but only after the profile's folders exist; checking here lets
    // --dry-run report it and keeps a refused launch from writing anything.
    let helper = fs::canonicalize(&client)
        .unwrap_or_else(|_| client.clone())
        .with_file_name(gamebundle::SIGN_IN_HELPER);
    if !is_executable_file(&helper) {
        return Err(LaunchError::SignInHelperMissing {
            commit: engine_commit_name(engine_dir),
        });
    }

    // The client would load a real folder's libraries instead of the launch files checked below.
    let angle_link = engine_dir.join(ANGLE_LINK);
    if is_real_folder(&angle_link) {
        return Err(LaunchError::UncheckedGraphicsFolder);
    }

    check_launch_files(data_dir, recipe)?;
    let substitutes = recipe.substitutes(data_dir);

    let socket = socket_path(data_dir);
    if socket.as_os_str().len() > SOCKET_PATH_MAX {
        return Err(LaunchError::SocketPathTooLong {
            bytes: socket.as_os_str().len(),
        });
    }

    let program = Program::Engine {
        client,
        angle_link,
        angle_target: data_dir.join(LAUNCH_FILES_DIR).join("mvk-angle"),
    };
    Ok(launch_for(
        data_dir,
        &profile,
        &version,
        program,
        substitutes,
    ))
}

/// The files under [`LAUNCH_FILES_DIR`], outside [`SUBSTITUTES_DIR`], that bmac's recipes check by hash, with
/// `$BMAC_LAUNCH_HASHES` applied in a debug build, once per recipe naming each: what [`crate::launch_files`] fetches
/// must match these.
pub fn hashed_launch_files() -> Result<Vec<HashedFile>, LaunchError> {
    Ok(recipe::hashed_launch_files(&recipe::for_this_build()?))
}

/// The libraries bmac's recipes take from another version, with `$BMAC_LAUNCH_HASHES` applied in a debug build,
/// once per recipe naming each: what [`crate::launch_files`] reads out of Google Play's deliveries.
pub fn substitute_files() -> Result<Vec<SubstituteFile>, LaunchError> {
    Ok(recipe::substitute_files(&recipe::for_this_build()?))
}

/// The arguments, environment and folders every launch of `profile` on `version` gets, whichever program it starts.
fn launch_for(
    data_dir: &Path,
    profile: &Profile,
    version: &str,
    program: Program,
    substitutes: Vec<(String, PathBuf)>,
) -> Launch {
    let launch_files = data_dir.join(LAUNCH_FILES_DIR);
    let xdg_data = data_dir.join(XDG_DATA);
    let run_folder = data_dir.join(RUN_DIR).join(version);
    let profile_data = paths::profile_data_dir(data_dir, profile.id());
    let game_cache = data_dir.join(paths::GAME_CACHE_DIR).join(profile.id());
    let xdg_cache = data_dir.join(XDG_CACHE);
    let mods = launch_files.join("mods");
    let (width, height) = profile
        .window()
        .map_or((WINDOW_WIDTH, WINDOW_HEIGHT), |size| {
            (size.width(), size.height())
        });
    let mut args: Vec<OsString> = Vec::new();
    let mut arg = |flag: &str, value: &OsStr| {
        args.push(flag.into());
        args.push(value.to_owned());
    };
    arg("-dg", run_folder.as_os_str());
    arg("-dd", profile_data.as_os_str());
    arg("-dc", game_cache.as_os_str());
    arg("-wt", OsStr::new(profile.name()));
    arg("-ww", OsStr::new(&width.to_string()));
    arg("-wh", OsStr::new(&height.to_string()));
    arg("-m", mods.as_os_str());

    let app = gamebundle::bundle_dir(data_dir);
    Launch {
        data_dir: data_dir.to_path_buf(),
        profile: profile.clone(),
        executable: gamebundle::Part::Executable.path(&app),
        program,
        args,
        env: vec![
            ("XDG_DATA_HOME", xdg_data.clone()),
            ("XDG_CACHE_HOME", xdg_cache.clone()),
        ],
        working_dir: profile_data.clone(),
        folders: vec![profile_data, game_cache, xdg_data, xdg_cache],
        version_folder: paths::versions_dir(data_dir).join(version),
        run_folder,
        substitutes,
    }
}

/// Where the client creates its `file_handler` socket under the launch's `XDG_DATA_HOME`.
pub fn socket_path(data_dir: &Path) -> PathBuf {
    data_dir.join(XDG_DATA).join("mcpelauncher/file_handler")
}

fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Whether `path` starts with `#!`, which makes the kernel run it through an interpreter.
fn is_script(path: &Path) -> Result<bool, LaunchError> {
    let mut start = Vec::with_capacity(2);
    fs::File::open(path)
        .and_then(|file| file.take(2).read_to_end(&mut start))
        .map_err(|_| LaunchError::GameClientNotExecutable)?;
    Ok(start == b"#!")
}

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn engine_commit_name(engine_dir: &Path) -> String {
    engine_dir
        .file_name()
        .map(|name| name.to_string_lossy().chars().take(7).collect())
        .unwrap_or_default()
}

/// Lays out what the client needs: the profile's folders, the run folder, the graphics link beside the engine and
/// the helper bundle. A stand-in gets the folders and the run folder only.
pub fn prepare(launch: &Launch) -> Result<(), LaunchError> {
    for folder in &launch.folders {
        fs::create_dir_all(folder).map_err(|source| write_error(folder, source))?;
    }
    build_run_folder(launch)?;
    let Program::Engine {
        client,
        angle_link,
        angle_target,
    } = &launch.program
    else {
        return Ok(());
    };
    link_angle(angle_link, angle_target)?;
    let bundle = gamebundle::ensure(&launch.data_dir, client, gamebundle::ICON)?;
    debug_assert_eq!(bundle.executable(), launch.executable);
    Ok(())
}

/// Creates this launch's log, `<data dir>/logs/<profile id>/<UTC stamp>.log`, and deletes all but the profile's
/// newest [`KEEP_LOGS`].
pub fn open_log(launch: &Launch) -> Result<GameLog, LaunchError> {
    GameLog::create(
        &paths::logs_dir(&launch.data_dir),
        launch.profile.id(),
        SystemTime::now(),
    )
}

/// What a caller of [`begin`] does between its steps. Each method's default does nothing. An error from a method
/// ends the launch there, and [`begin`] returns it; whatever the steps before it wrote stays.
pub trait Steps {
    /// What [`begin`] fails with: a step's own error, or one of the launch's.
    type Error: From<LaunchError>;

    /// After the check passes, before the claim.
    fn checked(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Once, when another process holds the claim's lock and the claim waits for it.
    fn waiting(&mut self) {}

    /// After [`prepare`], before the log is created.
    fn prepared(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    /// After the log is created, before the game starts.
    fn log_opened(&mut self, _log: &GameLog) {}
}

/// [`Steps`] that add nothing.
pub struct NoSteps;

impl Steps for NoSteps {
    type Error = LaunchError;
}

/// A game [`begin`] started.
pub struct Started {
    pub playing: Playing,
    /// A reader of the game's log from its start, for [`Playing::wait_following`].
    pub log: fs::File,
}

/// Starts the profile `profile_id`'s game: [`check`], [`claim_waiting`], [`prepare`], [`open_log`] and
/// [`Claim::start`], with `steps` called between them.
///
/// A claim that had to wait is followed by a second [`plan`], and only that one is used. So is a claim that did not,
/// if the profile changed or its version went since the check. The second plan can refuse the launch as the first can.
/// That covers a wait and the gap before the claim, but not a [`profiles::delete`] after the last look, which takes no
/// claim: the game then starts for a profile that is off the list, on the data that such a delete keeps.
pub fn begin<S: Steps>(
    data_dir: &Path,
    engine_dir: &Path,
    profile_id: &str,
    steps: &mut S,
) -> Result<Started, S::Error> {
    begin_with(data_dir, || plan(data_dir, engine_dir, profile_id), steps)
}

/// [`begin`] with [`Launch::with_input_socket`]. For `bmac launch --input-socket` only: the app starts games with
/// [`begin`], which has no way to take a socket.
pub fn begin_with_input_socket<S: Steps>(
    data_dir: &Path,
    engine_dir: &Path,
    profile_id: &str,
    input_socket: &InputSocket,
    steps: &mut S,
) -> Result<Started, S::Error> {
    begin_with(
        data_dir,
        || Ok(plan(data_dir, engine_dir, profile_id)?.with_input_socket(input_socket)),
        steps,
    )
}

/// [`begin`] with the [`plan`] passed in, so tests can plan with a stand-in of their own.
fn begin_with<S: Steps>(
    data_dir: &Path,
    plan: impl Fn() -> Result<Launch, LaunchError>,
    steps: &mut S,
) -> Result<Started, S::Error> {
    refuse_while_playing(data_dir)?;
    let mut planned = plan()?;
    steps.checked()?;
    let mut waited = false;
    let claim = claim_waiting(data_dir, || {
        waited = true;
        steps.waiting();
    })?;
    if waited || !planned.is_current() {
        planned = plan()?;
    }
    prepare(&planned)?;
    steps.prepared()?;
    let log = open_log(&planned)?;
    steps.log_opened(&log);
    let reader = log.reader().map_err(LaunchError::Start)?;
    let playing = claim.start(&planned, &log)?;
    Ok(Started {
        playing,
        log: reader,
    })
}

fn write_error(path: &Path, source: io::Error) -> LaunchError {
    LaunchError::Write {
        path: path.to_path_buf(),
        source,
    }
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn tmp_sibling(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Builds the run folder under a temporary name, then puts it in place of the old one, so a stale entry from an
/// earlier layout never survives.
fn build_run_folder(launch: &Launch) -> Result<(), LaunchError> {
    let run = &launch.run_folder;
    let tmp = tmp_sibling(run);
    let built = fill_run_folder(&tmp, &launch.version_folder, &launch.substitutes);
    let placed = built.and_then(|()| {
        match fs::symlink_metadata(run) {
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(run)?,
            Ok(_) => fs::remove_file(run)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        fs::rename(&tmp, run)
    });
    placed.map_err(|source| {
        let _ = fs::remove_dir_all(&tmp);
        write_error(run, source)
    })
}

/// Every entry of the version folder as a link, except `lib/` and `lib/arm64-v8a/`, which are real folders so
/// that a substitute can stand in for one library.
fn fill_run_folder(
    run: &Path,
    version: &Path,
    substitutes: &[(String, PathBuf)],
) -> io::Result<()> {
    if fs::symlink_metadata(run).is_ok() {
        fs::remove_dir_all(run)?;
    }
    fs::create_dir_all(run.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let abi = Path::new(ABI_DIR);
    let lib = abi.parent().ok_or(io::ErrorKind::InvalidInput)?;
    link_entries(version, run, &[lib])?;
    link_entries(&version.join(lib), &run.join(lib), &[abi])?;
    link_entries(&version.join(abi), &run.join(abi), &[])?;
    for (file, target) in substitutes {
        let link = run.join(abi).join(file);
        if fs::symlink_metadata(&link).is_ok() {
            fs::remove_file(&link)?;
        }
        symlink(target, link)?;
    }
    Ok(())
}

/// Creates `to` and links each entry of `from` into it, skipping the entries named in `real`, which become
/// real folders for the caller to fill. `real` holds paths relative to the version folder.
fn link_entries(from: &Path, to: &Path, real: &[&Path]) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let name = entry?.file_name();
        let is_real = real.iter().any(|path| path.file_name() == Some(&name));
        if !is_real {
            symlink(from.join(&name), to.join(&name))?;
        }
    }
    Ok(())
}

/// Links `link` to `target`, refusing a real folder there as [`plan`] does. A link to anywhere else is replaced.
fn link_angle(link: &Path, target: &Path) -> Result<(), LaunchError> {
    match fs::symlink_metadata(link) {
        Ok(meta) if meta.is_symlink() => {
            if fs::read_link(link).ok().as_deref() == Some(target) {
                return Ok(());
            }
        }
        Ok(meta) if meta.is_dir() => return Err(LaunchError::UncheckedGraphicsFolder),
        Ok(_) => return Err(LaunchError::AngleNotAFolder(link.to_path_buf())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(source) => return Err(write_error(link, source)),
    }
    let tmp = tmp_sibling(link);
    let linked = link
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))
        .and_then(fs::create_dir_all)
        .and_then(|()| symlink(target, &tmp))
        .and_then(|()| fs::rename(&tmp, link));
    linked.map_err(|source| {
        let _ = fs::remove_file(&tmp);
        write_error(link, source)
    })
}

#[derive(Debug)]
pub enum LaunchError {
    RelativeCoreCache,
    /// `$BMAC_GAME_CLIENT` is not an absolute path (debug builds only).
    RelativeGameClient,
    /// `$BMAC_GAME_CLIENT` does not name an executable file (debug builds only).
    GameClientNotExecutable,
    /// `$BMAC_GAME_CLIENT` names a `#!` script, whose argv[0] the kernel replaces (debug builds only).
    GameClientIsScript,
    NoHome,
    UnknownProfile {
        id: String,
    },
    Profiles(ProfileError),
    NoVersion {
        name: String,
    },
    Versions(InstalledError),
    NotInstalled {
        version: String,
    },
    NoRecipe {
        version: String,
    },
    EngineNotBuilt {
        commit: String,
    },
    /// The engine build has no sign-in window beside its client.
    SignInHelperMissing {
        commit: String,
    },
    /// A file the launch needs beyond the engine and the game's own folder.
    MissingFile {
        role: Role,
        file: &'static str,
    },
    /// A launch file whose size or hash is not the one its recipe expects.
    WrongBuild {
        role: Role,
        file: &'static str,
    },
    UnreadableFile {
        role: Role,
        file: &'static str,
        source: io::Error,
    },
    /// `$BMAC_LAUNCH_HASHES` could not be used (debug builds only).
    BadHashOverride {
        reason: String,
    },
    StrayPatches,
    /// The engine build has a real graphics folder where bmac links the checked graphics files.
    UncheckedGraphicsFolder,
    SocketPathTooLong {
        bytes: usize,
    },
    AngleNotAFolder(PathBuf),
    /// The logs folder, or a profile's folder in it, is a symbolic link.
    LinkedLogFolder(PathBuf),
    Bundle(GameBundleError),
    /// A game runs, started by this or another bmac process; `profile` is its profile's id.
    Playing {
        profile: String,
    },
    /// The game's process could not be started.
    Start(io::Error),
    /// `ps` could not say whether the recorded game still runs, or a signal to it failed.
    ProcessCheck(io::Error),
    /// The game was killed and has still not ended.
    StillRunning {
        pid: u32,
    },
    /// The data folder, the running game's record or its lock is a symbolic link.
    LinkedRunningRecord(PathBuf),
    /// The running game's record, or a stop request, could not be read or parsed.
    BadRunningRecord {
        path: PathBuf,
        reason: String,
    },
    Write {
        path: PathBuf,
        source: io::Error,
    },
}

impl From<ProfileError> for LaunchError {
    fn from(error: ProfileError) -> Self {
        Self::Profiles(error)
    }
}

impl From<InstalledError> for LaunchError {
    fn from(error: InstalledError) -> Self {
        Self::Versions(error)
    }
}

impl From<GameBundleError> for LaunchError {
    fn from(error: GameBundleError) -> Self {
        Self::Bundle(error)
    }
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RelativeCoreCache => write!(f, "{CORE_CACHE_ENV} must be an absolute path"),
            Self::RelativeGameClient => write!(f, "{GAME_CLIENT_ENV} must be an absolute path"),
            Self::GameClientNotExecutable => {
                write!(f, "{GAME_CLIENT_ENV} does not name an executable file")
            }
            Self::GameClientIsScript => write!(
                f,
                "{GAME_CLIENT_ENV} names a script; it must be a compiled program, as the kernel replaces a \
                 script's argv[0], which bmac checks to tell whether the game runs"
            ),
            Self::NoHome => {
                f.write_str("HOME is not an absolute path, so bmac cannot find the engine")
            }
            Self::UnknownProfile { id } => write!(
                f,
                "no profile has the id {id:?}; \"bmac profiles list\" lists them"
            ),
            Self::Profiles(error) => write!(f, "{error}"),
            Self::NoVersion { name } => write!(
                f,
                "the profile {name:?} has no game version; set one with \"bmac profiles set-version\""
            ),
            Self::Versions(error) => write!(f, "{error}"),
            Self::NotInstalled { version } => write!(
                f,
                "{version} is not installed; \"bmac versions download {version}\" installs it"
            ),
            Self::NoRecipe { version } => write!(
                f,
                "bmac has no launch recipe for {version}; it starts {}",
                recipe::builtin()
                    .iter()
                    .map(|recipe| recipe.version)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::EngineNotBuilt { commit } => write!(
                f,
                "the engine at commit {commit} is not built; run \"just core\" (scripts/fetch-core.sh)"
            ),
            Self::SignInHelperMissing { commit } => write!(
                f,
                "the engine at commit {commit} has no sign-in window ({}) beside its client; run \"just core\" \
                 (scripts/fetch-core.sh)",
                gamebundle::SIGN_IN_HELPER
            ),
            Self::MissingFile { role, file } => write!(
                f,
                "a launch file is missing: {role} ({file}); run \"bmac launch-files fetch\""
            ),
            Self::WrongBuild { role, file } => write!(
                f,
                "a launch file is not the expected build: {role} ({file}); run \"bmac launch-files fetch\""
            ),
            Self::UnreadableFile { role, file, source } => {
                write!(f, "could not read a launch file: {role} ({file}): {source}")
            }
            Self::BadHashOverride { reason } => {
                write!(f, "could not use {LAUNCH_HASHES_ENV}: {reason}")
            }
            Self::StrayPatches => write!(
                f,
                "{LAUNCH_FILES_DIR}/{STRAY_PATCHES} exists, and the mod would copy it into the game folder; \
                 remove it"
            ),
            Self::UncheckedGraphicsFolder => f.write_str(
                "the engine build has its own graphics folder, which bmac has not checked; remove it so bmac can \
                 link the checked graphics files in its place",
            ),
            Self::SocketPathTooLong { bytes } => write!(
                f,
                "the data folder's path is too long: the game's socket path would be {bytes} bytes, and macOS \
                 allows {SOCKET_PATH_MAX}"
            ),
            Self::AngleNotAFolder(path) => write!(
                f,
                "{} is not a folder or a link; the game looks for its graphics libraries there",
                path.display()
            ),
            Self::LinkedLogFolder(path) => write!(
                f,
                "{} is a symbolic link; bmac keeps game logs only in a real folder",
                path.display()
            ),
            Self::Bundle(error) => write!(f, "{error}"),
            Self::Playing { profile } => write!(
                f,
                "a game is running for the profile {profile:?}; \"bmac stop\" stops it"
            ),
            Self::Start(error) => write!(f, "could not start the game: {error}"),
            Self::ProcessCheck(error) => {
                write!(f, "could not check the running game's process: {error}")
            }
            Self::StillRunning { pid } => {
                write!(f, "the game (pid {pid}) was killed and has not ended")
            }
            Self::LinkedRunningRecord(path) => write!(
                f,
                "{} is a symbolic link; bmac keeps the running game's record only in its own folder",
                path.display()
            ),
            Self::BadRunningRecord { path, reason } => write!(
                f,
                "could not read {}: {reason}; delete it once no game is running",
                path.display()
            ),
            Self::Write { path, source } => {
                write!(f, "could not write {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for LaunchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Profiles(error) => Some(error),
            Self::Versions(error) => Some(error),
            Self::Bundle(error) => Some(error),
            Self::Start(error) | Self::ProcessCheck(error) => Some(error),
            Self::Write { source, .. } | Self::UnreadableFile { source, .. } => Some(source),
            _ => None,
        }
    }
}
