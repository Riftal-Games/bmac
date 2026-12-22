use std::fs;
use std::io;
use std::ops::Deref;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::gamebundle::{GameBundleError, SIGN_IN_HELPER};
use launcher_core::installed::InstalledError;
use launcher_core::launch::{
    self, ANGLE_LINK, BUILT_MARKER, CLIENT, LAUNCH_FILES_DIR, LaunchError, Playing,
    REQUIRED_LAUNCH_FILES, Role, SUBSTITUTES_DIR,
};
use launcher_core::paths;
use launcher_core::profiles::{self, PROFILES_FILE, ProfileError};
use serde_json::{Value, json};

use super::{
    GameEvent, GameOutcome, GameState, LOG_INTERVAL, batch, game_check_from, game_launch_from,
    game_stop_from, launch_error, refusal,
};
use crate::ipc::ErrorKind;

/// The version 1.26.71.1's recipe takes its `libmaesdk.so` from.
const VERSION: &str = "1.26.71.1";
const SUBSTITUTE_FROM: &str = "1.26.0.2";

/// A test's folder, removed when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Not `temp_dir()`: its path on macOS is long, and a launch puts a socket under the data folder.
fn scratch(test: &str) -> Scratch {
    let dir = Path::new("/tmp").join(format!("bmac-app-game-{}-{test}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    Scratch(fs::canonicalize(dir).unwrap())
}

/// A folder shared with other tests could be removed by one while another creates its own in it.
#[test]
fn a_scratch_folder_is_directly_in_tmp_and_removed_at_the_end() {
    let s = scratch("own-folder");
    let dir = s.0.clone();
    assert!(dir.is_dir());
    assert_eq!(dir.parent(), Some(&*fs::canonicalize("/tmp").unwrap()));
    drop(s);
    assert!(!dir.exists());
}

/// A version folder as an extraction leaves it, with empty stand-ins for the files the listing and the recipe
/// look for.
fn install(data_dir: &Path, name: &str) {
    let folder = paths::versions_dir(data_dir).join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(library.with_file_name("libmaesdk.so"), b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
}

/// A data folder with 1.26.71.1 and the version its recipe borrows from installed, `p1` "Default" on 1.26.71.1 and
/// `p2` "Survival" with no version.
fn data_folder(root: &Path) -> PathBuf {
    let data = root.join("data");
    install(&data, VERSION);
    let first = profiles::list(&data).unwrap();
    assert_eq!(first[0].version(), Some(VERSION));
    profiles::create(&data, "Survival", None).unwrap();
    data
}

fn executable(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// An engine build folder as `just core` leaves it: built, with the client and the sign-in window beside it.
fn engine(root: &Path) -> PathBuf {
    let engine = root.join("engine");
    let client = engine.join(CLIENT);
    executable(&client);
    executable(&client.with_file_name(SIGN_IN_HELPER));
    fs::write(engine.join(BUILT_MARKER), b"").unwrap();
    engine
}

/// Every launch file the recipe needs, none of them the build it expects.
fn wrong_launch_files(data: &Path) {
    for file in REQUIRED_LAUNCH_FILES {
        let path = data.join(LAUNCH_FILES_DIR).join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"not the expected build").unwrap();
    }
    let substitute = data
        .join(LAUNCH_FILES_DIR)
        .join(SUBSTITUTES_DIR)
        .join(SUBSTITUTE_FROM)
        .join("libmaesdk.so");
    fs::create_dir_all(substitute.parent().unwrap()).unwrap();
    fs::write(substitute, b"not the expected build").unwrap();
}

/// Takes every permission from a file or folder until dropped, then gives its mode back, so a failed assertion
/// leaves nothing the scratch folder's removal cannot remove.
struct Unreadable {
    path: PathBuf,
    mode: u32,
}

impl Unreadable {
    fn new(path: &Path) -> Self {
        let mode = fs::metadata(path).unwrap().permissions().mode();
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        Self {
            path: path.to_path_buf(),
            mode,
        }
    }
}

impl Drop for Unreadable {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(self.mode));
    }
}

/// Names the test that a copy of this test binary runs, in that copy's environment.
const CHILD_ENV: &str = "BMAC_APP_GAME_CHECK_CHILD";

/// The stand-in's own variables, which a launch passes on to it.
const FAKE_GAME_ENV: [&str; 3] = [
    "FAKE_GAME_EXIT",
    "FAKE_GAME_IGNORE_TERM",
    "FAKE_GAME_SILENT",
];

/// Runs `body` in a copy of this test binary whose environment has no launch overrides and no stand-in variables,
/// except `client` as `BMAC_GAME_CLIENT` when given and the variables in `env`. A check reads both overrides, a
/// started stand-in reads its own, and this binary forbids `unsafe`, so it cannot change its own environment; the
/// shell's would otherwise decide the answer.
fn in_child(test: &str, client: Option<&Path>, env: &[(&str, &str)], body: fn()) {
    if std::env::var_os(CHILD_ENV).is_some_and(|name| name == *test) {
        return body();
    }
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", &format!("game::tests::{test}"), "--nocapture"])
        .env(CHILD_ENV, test)
        .env_remove(launch::GAME_CLIENT_ENV)
        .env_remove(launch::LAUNCH_HASHES_ENV)
        .stdin(Stdio::null());
    for name in FAKE_GAME_ENV {
        command.env_remove(name);
    }
    command.envs(env.iter().copied());
    if let Some(client) = client {
        command.env(launch::GAME_CLIENT_ENV, client);
    }
    let output = command.output().expect("run this test binary again");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("1 passed"), "{stdout}\n{stderr}");
}

/// The answer as the UI receives it, `{"error": kind}` for an error. Every answer is checked to hold no path and
/// no file name. Only [`in_child`]'s copy runs checks, so the shell's environment never decides an answer.
fn check(data: &Path, engine: &Path, profile: &str) -> Value {
    assert!(
        std::env::var_os(CHILD_ENV).is_some(),
        "a check runs only in a child started by in_child"
    );
    let result = tauri::async_runtime::block_on(game_check_from(
        data.to_path_buf(),
        engine.to_path_buf(),
        profile.to_owned(),
    ));
    shown(result)
}

fn shown(result: Result<GameState, ErrorKind>) -> Value {
    let value = match result {
        Ok(state) => serde_json::to_value(state).unwrap(),
        Err(kind) => json!({ "error": kind }),
    };
    let text = value.to_string();
    assert!(
        !text.contains('/') && !text.contains('.') && !text.contains("tmp"),
        "{text} holds a path or a file name"
    );
    value
}

#[test]
fn a_profile_with_no_version_is_no_version() {
    in_child("a_profile_with_no_version_is_no_version", None, &[], || {
        let root = scratch("no-version");
        let data = data_folder(&root);
        assert_eq!(
            check(&data, &engine(&root), "p2"),
            json!({"state": "no_version"})
        );
    });
}

#[test]
fn a_profile_whose_version_is_gone_is_not_installed() {
    in_child(
        "a_profile_whose_version_is_gone_is_not_installed",
        None,
        &[],
        || {
            let root = scratch("not-installed");
            let data = data_folder(&root);
            fs::remove_dir_all(paths::versions_dir(&data).join(VERSION)).unwrap();
            assert_eq!(
                check(&data, &engine(&root), "p1"),
                json!({"state": "not_installed"})
            );
        },
    );
}

#[test]
fn a_version_bmac_cannot_start_is_no_recipe() {
    in_child(
        "a_version_bmac_cannot_start_is_no_recipe",
        None,
        &[],
        || {
            let root = scratch("no-recipe");
            let data = root.join("data");
            install(&data, "1.21.72.01");
            profiles::list(&data).unwrap();
            assert_eq!(
                check(&data, &engine(&root), "p1"),
                json!({"state": "no_recipe"})
            );
        },
    );
}

#[test]
fn an_engine_not_built_or_not_as_expected_is_engine_missing() {
    in_child(
        "an_engine_not_built_or_not_as_expected_is_engine_missing",
        None,
        &[],
        || {
            let root = scratch("engine-missing");
            let data = data_folder(&root);
            wrong_launch_files(&data);
            let missing = root.join("no-engine");
            assert_eq!(
                check(&data, &missing, "p1"),
                json!({"state": "engine_missing"})
            );

            let built = engine(&root);
            let helper = built.join(CLIENT).with_file_name(SIGN_IN_HELPER);
            fs::remove_file(&helper).unwrap();
            assert_eq!(
                check(&data, &built, "p1"),
                json!({"state": "engine_missing"})
            );

            executable(&helper);
            fs::create_dir_all(built.join(ANGLE_LINK)).unwrap();
            assert_eq!(
                check(&data, &built, "p1"),
                json!({"state": "engine_missing"})
            );
        },
    );
}

#[test]
fn no_launch_files_is_files_missing() {
    in_child("no_launch_files_is_files_missing", None, &[], || {
        let root = scratch("files-missing");
        let data = data_folder(&root);
        assert_eq!(
            check(&data, &engine(&root), "p1"),
            json!({"state": "files_missing"})
        );
    });
}

#[test]
fn launch_files_of_another_build_are_files_wrong() {
    in_child(
        "launch_files_of_another_build_are_files_wrong",
        None,
        &[],
        || {
            let root = scratch("files-wrong");
            let data = data_folder(&root);
            wrong_launch_files(&data);
            assert_eq!(
                check(&data, &engine(&root), "p1"),
                json!({"state": "files_wrong"})
            );
        },
    );
}

#[test]
fn an_unknown_profile_is_an_error() {
    in_child("an_unknown_profile_is_an_error", None, &[], || {
        let root = scratch("unknown-profile");
        let data = data_folder(&root);
        assert_eq!(
            check(&data, &engine(&root), "p9"),
            json!({"error": "unknown_profile"})
        );
        let empty = root.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(
            check(&empty, &engine(&root), "p1"),
            json!({"error": "unknown_profile"})
        );
        assert!(
            !empty.join(PROFILES_FILE).exists(),
            "a check wrote a profiles file"
        );
    });
}

#[test]
fn an_unreadable_data_folder_is_disk() {
    in_child("an_unreadable_data_folder_is_disk", None, &[], || {
        let root = scratch("disk");
        let data = data_folder(&root);
        let engine = engine(&root);
        let profiles_file = data.join(PROFILES_FILE);

        let unreadable_file = {
            let _unreadable = Unreadable::new(&profiles_file);
            check(&data, &engine, "p1")
        };
        let unreadable_folder = {
            let _unreadable = Unreadable::new(&data);
            check(&data, &engine, "p1")
        };

        assert_eq!(unreadable_file, json!({"error": "disk"}));
        assert_eq!(unreadable_folder, json!({"error": "disk"}));
    });
}

/// Every launch error, with the check's answer for it: a state, or `{"error": kind}`.
fn refusals() -> Vec<(LaunchError, Value)> {
    let path = || PathBuf::from("/private/tmp/bmac-data/launch-files/mvk-angle/libEGL.dylib");
    let io = || io::Error::other("/private/tmp/bmac-data/game-running.json: denied");
    vec![
        (LaunchError::RelativeCoreCache, json!({"error": "internal"})),
        (
            LaunchError::RelativeGameClient,
            json!({"error": "internal"}),
        ),
        (
            LaunchError::GameClientNotExecutable,
            json!({"error": "internal"}),
        ),
        (
            LaunchError::GameClientIsScript,
            json!({"error": "internal"}),
        ),
        (LaunchError::NoHome, json!({"error": "internal"})),
        (
            LaunchError::UnknownProfile { id: "p9".into() },
            json!({"error": "unknown_profile"}),
        ),
        (
            LaunchError::Profiles(ProfileError::Read(io())),
            json!({"error": "disk"}),
        ),
        (
            LaunchError::Profiles(ProfileError::Invalid("/private/tmp/profiles.json".into())),
            json!({"error": "unusable"}),
        ),
        (
            LaunchError::NoVersion {
                name: "Survival".into(),
            },
            json!({"state": "no_version"}),
        ),
        (
            LaunchError::Versions(InstalledError::Read(io())),
            json!({"error": "disk"}),
        ),
        (
            LaunchError::NotInstalled {
                version: VERSION.into(),
            },
            json!({"state": "not_installed"}),
        ),
        (
            LaunchError::NoRecipe {
                version: "1.21.72.01".into(),
            },
            json!({"state": "no_recipe"}),
        ),
        (
            LaunchError::EngineNotBuilt {
                commit: "abc1234".into(),
            },
            json!({"state": "engine_missing"}),
        ),
        (
            LaunchError::SignInHelperMissing {
                commit: "abc1234".into(),
            },
            json!({"state": "engine_missing"}),
        ),
        (
            LaunchError::MissingFile {
                role: Role::Graphics,
                file: "libEGL.dylib",
            },
            json!({"state": "files_missing"}),
        ),
        (
            LaunchError::WrongBuild {
                role: Role::Libmaesdk {
                    from: SUBSTITUTE_FROM,
                },
                file: "libmaesdk.so",
            },
            json!({"state": "files_wrong"}),
        ),
        (
            LaunchError::UnreadableFile {
                role: Role::PlayFab,
                file: "libPlayFabMultiplayer.so",
                source: io(),
            },
            json!({"error": "disk"}),
        ),
        (
            LaunchError::BadHashOverride {
                reason: "/private/tmp/hashes.txt".into(),
            },
            json!({"error": "internal"}),
        ),
        (LaunchError::StrayPatches, json!({"state": "files_wrong"})),
        (
            LaunchError::UncheckedGraphicsFolder,
            json!({"state": "engine_missing"}),
        ),
        (
            LaunchError::SocketPathTooLong { bytes: 120 },
            json!({"error": "disk"}),
        ),
        (
            LaunchError::AngleNotAFolder(path()),
            json!({"error": "internal"}),
        ),
        (
            LaunchError::LinkedLogFolder(path()),
            json!({"error": "internal"}),
        ),
        (
            LaunchError::Bundle(GameBundleError::Write {
                path: path(),
                source: io(),
            }),
            json!({"error": "internal"}),
        ),
        (
            LaunchError::Playing {
                profile: "p2".into(),
            },
            json!({"state": "playing", "profileId": "p2"}),
        ),
        (LaunchError::Start(io()), json!({"error": "internal"})),
        (
            LaunchError::ProcessCheck(io()),
            json!({"error": "internal"}),
        ),
        (
            LaunchError::StillRunning { pid: 4242 },
            json!({"error": "internal"}),
        ),
        (
            LaunchError::LinkedRunningRecord(path()),
            json!({"error": "disk"}),
        ),
        (
            LaunchError::BadRunningRecord {
                path: path(),
                reason: "/private/tmp/bmac-data/game-running.json".into(),
            },
            json!({"error": "disk"}),
        ),
        (
            LaunchError::Write {
                path: path(),
                source: io(),
            },
            json!({"error": "disk"}),
        ),
    ]
}

#[test]
fn every_refusal_is_a_fixed_state_or_kind_without_its_paths() {
    for (error, expected) in refusals() {
        let reason = error.to_string();
        assert_eq!(shown(refusal(error)), expected, "{reason}");
    }
}

#[test]
fn a_launch_that_cannot_start_fails_with_the_checks_state_as_its_kind() {
    for (error, expected) in refusals() {
        let reason = error.to_string();
        let kind = expected.get("state").unwrap_or(&expected["error"]);
        assert_eq!(json!(launch_error(error)), *kind, "{reason}");
    }
}

#[cfg(debug_assertions)]
#[test]
fn ready_then_playing_while_a_stand_in_runs() {
    let name = "ready_then_playing_while_a_stand_in_runs";
    // The child returns before `fake_game()`, so only the parent runs cargo.
    if std::env::var_os(CHILD_ENV).is_some_and(|test| test == name) {
        return ready_then_playing();
    }
    in_child(name, Some(fake_game()), &[], ready_then_playing);
}

/// Stops the game when the test ends, passed or failed, so a failed assertion leaves no stand-in running.
struct Stopping(Option<Playing>);

impl Stopping {
    fn stop(mut self) {
        if let Some(playing) = self.0.take() {
            playing.stop().unwrap();
        }
    }
}

impl Drop for Stopping {
    fn drop(&mut self) {
        if let Some(playing) = self.0.take() {
            let _ = playing.stop();
        }
    }
}

/// Runs in the child, whose `BMAC_GAME_CLIENT` makes a launch start `fake_game` without an engine or launch files.
fn ready_then_playing() {
    let root = scratch("stand-in");
    let data = data_folder(&root);
    profiles::set_version(&data, "p2", VERSION).unwrap();
    let engine = root.join("no-engine");
    assert_eq!(check(&data, &engine, "p1"), json!({"state": "ready"}));

    let started = launch::check(&data, &engine, "p1").unwrap();
    launch::prepare(&started).unwrap();
    let log = launch::open_log(&started).unwrap();
    let playing = Stopping(Some(
        launch::claim(&data).unwrap().start(&started, &log).unwrap(),
    ));
    let playing_p1 = json!({"state": "playing", "profileId": "p1"});
    assert_eq!(check(&data, &engine, "p1"), playing_p1);
    assert_eq!(check(&data, &engine, "p2"), playing_p1);

    playing.stop();
    assert_eq!(check(&data, &engine, "p1"), json!({"state": "ready"}));
    assert_eq!(check(&data, &engine, "p2"), json!({"state": "ready"}));
}

/// launcher-core's `examples/fake_game.rs`, built once for the whole test binary. Cargo prints the built
/// executable's path, wherever its build folder is.
fn fake_game() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let output = Command::new(env!("CARGO"))
            .args([
                "build",
                "-p",
                "launcher-core",
                "--example",
                "fake_game",
                "--message-format=json",
            ])
            .stderr(Stdio::inherit())
            .output()
            .expect("run cargo");
        assert!(output.status.success(), "cargo could not build fake_game");
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|message| {
                message["reason"] == "compiler-artifact" && message["target"]["name"] == "fake_game"
            })
            .and_then(|message| message["executable"].as_str().map(PathBuf::from))
            .expect("cargo named no fake_game executable")
    })
}

/// Each event a launch's channel received, with the time it arrived.
type Received = Vec<(Instant, GameEvent)>;

/// What a launch's channel received, and a signal for each new event.
#[derive(Clone, Default)]
struct Events(Arc<(Mutex<Received>, Condvar)>);

impl Events {
    fn emit(&self) -> impl Fn(GameEvent) + Send + Sync + 'static {
        let events = self.clone();
        move |event| {
            let (list, changed) = &*events.0;
            list.lock().unwrap().push((Instant::now(), event));
            changed.notify_all();
        }
    }

    fn now(&self) -> Vec<GameEvent> {
        let list = self.0.0.lock().unwrap();
        list.iter().map(|(_, event)| event.clone()).collect()
    }

    /// The events with their times, once `done` holds for them, or a failed test after `within`.
    fn wait(
        &self,
        within: Duration,
        done: impl Fn(&[GameEvent]) -> bool,
    ) -> Vec<(Instant, GameEvent)> {
        let (list, changed) = &*self.0;
        let (list, timeout) = changed
            .wait_timeout_while(list.lock().unwrap(), within, |list| {
                let events: Vec<GameEvent> = list.iter().map(|(_, event)| event.clone()).collect();
                !done(&events)
            })
            .unwrap();
        assert!(
            !timeout.timed_out(),
            "waited {within:?} for events, got {list:?}"
        );
        list.clone()
    }

    fn exited(&self, within: Duration) -> Received {
        self.wait(within, |events| {
            events
                .iter()
                .any(|event| matches!(event, GameEvent::Exited { .. }))
        })
    }
}

fn lines(events: &[GameEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            GameEvent::Log { lines } => Some(lines.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// `profile`'s launch as the UI asks for it, from a child started by [`in_child`].
fn launch_game(
    data: &Path,
    engine: &Path,
    profile: &str,
    events: &Events,
) -> Result<(), ErrorKind> {
    assert!(
        std::env::var_os(CHILD_ENV).is_some(),
        "a launch runs only in a child started by in_child"
    );
    tauri::async_runtime::block_on(game_launch_from(
        data.to_path_buf(),
        engine.to_path_buf(),
        profile.to_owned(),
        events.emit(),
    ))
}

fn stop_game(data: &Path) -> Result<bool, ErrorKind> {
    tauri::async_runtime::block_on(game_stop_from(data.to_path_buf()))
}

/// A data folder whose `p1` is ready to start the stand-in, with no engine.
fn stand_in_folder(test: &str) -> (Scratch, PathBuf, PathBuf) {
    let root = scratch(test);
    let data = data_folder(&root);
    let engine = root.join("no-engine");
    (root, data, engine)
}

/// Stops whatever game runs on a data folder when the test ends, passed or failed, so a failed assertion leaves
/// no stand-in running. Declare it after the scratch folder, so it drops first.
struct StopsAtEnd(PathBuf);

impl Drop for StopsAtEnd {
    fn drop(&mut self) {
        let _ = launch::stop_running(&self.0);
    }
}

fn log_events(events: &[GameEvent]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, GameEvent::Log { .. }))
        .count()
}

/// [`in_child`] with the stand-in as the game client. The child returns before `fake_game()`, so only the parent
/// runs cargo.
#[cfg(debug_assertions)]
fn with_stand_in(test: &str, env: &[(&str, &str)], body: fn()) {
    if std::env::var_os(CHILD_ENV).is_some_and(|name| name == *test) {
        return body();
    }
    in_child(test, Some(fake_game()), env, body);
}

const LOADED: &str = "Loaded Minecraft library";
const GL: &str = "[GL] Version: OpenGL ES 3.1 (stand-in)";

/// Long enough for a debug build of the stand-in to start and print, on a loaded machine.
const PATIENCE: Duration = Duration::from_secs(20);

#[test]
fn a_launch_that_is_not_ready_fails_with_its_kind_and_sends_no_event() {
    in_child(
        "a_launch_that_is_not_ready_fails_with_its_kind_and_sends_no_event",
        None,
        &[],
        || {
            let root = scratch("launch-refused");
            let data = data_folder(&root);
            let engine = engine(&root);
            let events = Events::default();
            assert_eq!(
                launch_game(&data, &engine, "p2", &events),
                Err(ErrorKind::NoVersion)
            );
            assert_eq!(
                launch_game(&data, &engine, "p1", &events),
                Err(ErrorKind::FilesMissing)
            );
            assert_eq!(
                launch_game(&data, &engine, "p9", &events),
                Err(ErrorKind::UnknownProfile)
            );
            assert_eq!(events.now(), []);
            assert!(launch::running(&data).unwrap().is_none());
        },
    );
}

#[cfg(debug_assertions)]
#[test]
fn a_launch_sends_started_then_batched_lines_then_one_exit() {
    with_stand_in(
        "a_launch_sends_started_then_batched_lines_then_one_exit",
        &[],
        || {
            let (_root, data, engine) = stand_in_folder("launch-order");
            profiles::set_version(&data, "p2", VERSION).unwrap();
            let events = Events::default();
            let launched = launch_game(&data, &engine, "p1", &events);
            let _stops = StopsAtEnd(data.clone());
            assert_eq!(launched, Ok(()));
            assert_eq!(events.now().first(), Some(&GameEvent::Started));

            let second = Events::default();
            assert_eq!(
                launch_game(&data, &engine, "p2", &second),
                Err(ErrorKind::Playing)
            );
            assert_eq!(second.now(), []);

            // The stand-in prints two lines at once, then one a second, so ticks come in batches of their own.
            events.wait(PATIENCE, |events| log_events(events) >= 3);
            assert_eq!(stop_game(&data), Ok(true));
            let received = events.exited(PATIENCE);
            thread::sleep(LOG_INTERVAL * 3);
            assert_eq!(events.now().len(), received.len(), "an event after exited");

            let (times, received): (Vec<Instant>, Vec<GameEvent>) = received.into_iter().unzip();
            assert_eq!(received.first(), Some(&GameEvent::Started));
            assert_eq!(
                received.last(),
                Some(&GameEvent::Exited {
                    outcome: GameOutcome::Stopped
                })
            );
            let middle = &received[1..received.len() - 1];
            assert!(middle.len() >= 3, "{received:?}");
            for event in middle {
                assert!(
                    matches!(event, GameEvent::Log { lines } if !lines.is_empty()),
                    "{received:?}"
                );
            }
            let logs = &times[1..times.len() - 1];
            for pair in logs.windows(2) {
                assert!(pair[1] - pair[0] >= LOG_INTERVAL, "{:?}", pair[1] - pair[0]);
            }
            let lines = lines(&received);
            assert_eq!(lines[..3], [LOADED, GL, "tick 1"]);

            assert!(launch::running(&data).unwrap().is_none());
            assert_eq!(stop_game(&data), Ok(false));
        },
    );
}

#[cfg(debug_assertions)]
#[test]
fn an_exit_with_51_is_incompatible() {
    with_stand_in(
        "an_exit_with_51_is_incompatible",
        &[("FAKE_GAME_EXIT", "51")],
        || {
            let (_root, data, engine) = stand_in_folder("incompatible");
            let events = Events::default();
            let launched = launch_game(&data, &engine, "p1", &events);
            let _stops = StopsAtEnd(data.clone());
            assert_eq!(launched, Ok(()));
            let received: Vec<GameEvent> = events
                .exited(PATIENCE)
                .into_iter()
                .map(|(_, event)| event)
                .collect();
            assert_eq!(lines(&received), [LOADED, GL]);
            assert_eq!(
                received.last(),
                Some(&GameEvent::Exited {
                    outcome: GameOutcome::Incompatible
                })
            );
            assert!(launch::running(&data).unwrap().is_none());
        },
    );
}

#[cfg(debug_assertions)]
#[test]
fn an_exit_with_another_code_is_crashed() {
    with_stand_in(
        "an_exit_with_another_code_is_crashed",
        &[("FAKE_GAME_EXIT", "3"), ("FAKE_GAME_SILENT", "1")],
        || {
            let (_root, data, engine) = stand_in_folder("crashed");
            let events = Events::default();
            let launched = launch_game(&data, &engine, "p1", &events);
            let _stops = StopsAtEnd(data.clone());
            assert_eq!(launched, Ok(()));
            let received: Vec<GameEvent> = events
                .exited(PATIENCE)
                .into_iter()
                .map(|(_, event)| event)
                .collect();
            assert_eq!(
                received,
                [
                    GameEvent::Started,
                    GameEvent::Exited {
                        outcome: GameOutcome::Crashed
                    }
                ]
            );
        },
    );
}

#[cfg(debug_assertions)]
#[test]
fn stop_resolves_once_a_game_that_ignores_it_is_killed() {
    with_stand_in(
        "stop_resolves_once_a_game_that_ignores_it_is_killed",
        &[("FAKE_GAME_IGNORE_TERM", "1")],
        || {
            let (_root, data, engine) = stand_in_folder("stop-ignored");
            let events = Events::default();
            let launched = launch_game(&data, &engine, "p1", &events);
            let _stops = StopsAtEnd(data.clone());
            assert_eq!(launched, Ok(()));
            events.wait(PATIENCE, |events| lines(events).len() >= 2);

            let asked = Instant::now();
            assert_eq!(stop_game(&data), Ok(true));
            assert!(
                asked.elapsed() >= launch::STOP_GRACE,
                "{:?}",
                asked.elapsed()
            );
            assert!(launch::running(&data).unwrap().is_none());

            let (_, last) = events.exited(PATIENCE).pop().unwrap();
            assert_eq!(
                last,
                GameEvent::Exited {
                    outcome: GameOutcome::Stopped
                }
            );
        },
    );
}

#[cfg(debug_assertions)]
#[test]
fn stop_reaches_a_game_another_launch_started() {
    with_stand_in("stop_reaches_a_game_another_launch_started", &[], || {
        let (_root, data, engine) = stand_in_folder("stop-other");
        let started = launch::check(&data, &engine, "p1").unwrap();
        launch::prepare(&started).unwrap();
        let log = launch::open_log(&started).unwrap();
        let playing = launch::claim(&data).unwrap().start(&started, &log);
        let _stops = StopsAtEnd(data.clone());
        let playing = playing.unwrap();
        // `bmac launch` waits on its game this way, and stops it when another bmac process asks.
        let waiting = thread::spawn(move || playing.wait(&AtomicBool::new(false)));

        assert_eq!(stop_game(&data), Ok(true));
        assert_eq!(waiting.join().unwrap().unwrap(), launch::Outcome::Stopped);
        assert!(launch::running(&data).unwrap().is_none());
    });
}

#[test]
fn stop_with_no_game_is_false_and_an_unreadable_record_is_disk() {
    let root = scratch("stop-none");
    let data = data_folder(&root);
    assert_eq!(stop_game(&data), Ok(false));
    fs::write(data.join(launch::RUNNING_FILE), b"not a record").unwrap();
    assert_eq!(stop_game(&data), Err(ErrorKind::Disk));
}

/// Sends `count` lines on a channel, `pause` after the first and `apart` after each other, then closes it.
fn feed(count: usize, pause: Duration, apart: Duration) -> mpsc::Receiver<String> {
    let (sender, received) = mpsc::channel();
    thread::spawn(move || {
        for line in 0..count {
            sender.send(format!("line {line}")).unwrap();
            thread::sleep(if line == 0 { pause } else { apart });
        }
    });
    received
}

#[test]
fn lines_go_out_in_order_at_most_one_batch_per_interval() {
    let mut batches: Vec<(Instant, Vec<String>)> = Vec::new();
    let lines = feed(60, Duration::from_millis(300), Duration::from_millis(5));
    batch(lines, LOG_INTERVAL, |lines| {
        batches.push((Instant::now(), lines));
    });

    let sent: Vec<String> = batches
        .iter()
        .flat_map(|(_, lines)| lines.clone())
        .collect();
    let expected: Vec<String> = (0..60).map(|line| format!("line {line}")).collect();
    assert_eq!(sent, expected);
    // With no batch before it, the first line goes out alone, before the pause ends.
    assert_eq!(batches[0].1, ["line 0"]);
    assert!(batches.len() >= 2, "{} batches", batches.len());
    for pair in batches.windows(2) {
        assert!(!pair[1].1.is_empty());
        assert!(
            pair[1].0 - pair[0].0 >= LOG_INTERVAL,
            "{:?}",
            pair[1].0 - pair[0].0
        );
    }
}

#[test]
fn no_lines_send_no_batch() {
    let mut batches = 0;
    batch(
        feed(0, Duration::ZERO, Duration::ZERO),
        LOG_INTERVAL,
        |_| batches += 1,
    );
    assert_eq!(batches, 0);
}

#[test]
fn events_are_tagged_json_for_the_ui() {
    let shown = |event| serde_json::to_value(event).unwrap();
    assert_eq!(shown(GameEvent::Started), json!({"event": "started"}));
    assert_eq!(
        shown(GameEvent::Log {
            lines: vec![LOADED.to_owned(), GL.to_owned()]
        }),
        json!({"event": "log", "lines": [LOADED, GL]})
    );
    let outcomes = [
        (GameOutcome::Quit, "quit"),
        (GameOutcome::Stopped, "stopped"),
        (GameOutcome::Incompatible, "incompatible"),
        (GameOutcome::Crashed, "crashed"),
    ];
    for (outcome, name) in outcomes {
        assert_eq!(
            shown(GameEvent::Exited { outcome }),
            json!({"event": "exited", "outcome": name})
        );
    }
}
