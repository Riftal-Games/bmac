use std::fs;
use std::io;
use std::ops::Deref;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::gamebundle::{GameBundleError, SIGN_IN_HELPER};
use launcher_core::installed::InstalledError;
use launcher_core::launch::{
    self, ANGLE_LINK, BUILT_MARKER, CLIENT, LAUNCH_FILES_DIR, LaunchError, Playing,
    REQUIRED_LAUNCH_FILES, Role,
};
use launcher_core::paths;
use launcher_core::profiles::{self, PROFILES_FILE, ProfileError};
use serde_json::{Value, json};

use super::{GameState, game_check_from, refusal};
use crate::ipc::ErrorKind;

/// The version 1.26.71.1's recipe takes its `libmaesdk.so` from.
const VERSION: &str = "1.26.71.1";
const SUBSTITUTE_FROM: &str = "1.26.0.2";

/// A test's folder, removed when the test ends, passed or failed, with the per-run folder above it once empty.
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
        if let Some(parent) = self.0.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

/// Not `temp_dir()`: its path on macOS is long, and a launch puts a socket under the data folder.
fn scratch(test: &str) -> Scratch {
    let dir = Path::new("/tmp")
        .join(format!("bmac-app-game-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    Scratch(fs::canonicalize(dir).unwrap())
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
    install(&data, SUBSTITUTE_FROM);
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

/// Runs `body` in a copy of this test binary whose environment has no launch overrides, except `client` as
/// `BMAC_GAME_CLIENT` when given. A check reads both overrides, and this binary forbids `unsafe`, so it cannot
/// change its own environment; the shell's would otherwise decide the answer.
fn in_child(test: &str, client: Option<&Path>, body: fn()) {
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
    in_child("a_profile_with_no_version_is_no_version", None, || {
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
    in_child("a_version_bmac_cannot_start_is_no_recipe", None, || {
        let root = scratch("no-recipe");
        let data = root.join("data");
        install(&data, "1.21.72.01");
        profiles::list(&data).unwrap();
        assert_eq!(
            check(&data, &engine(&root), "p1"),
            json!({"state": "no_recipe"})
        );
    });
}

#[test]
fn an_engine_not_built_or_not_as_expected_is_engine_missing() {
    in_child(
        "an_engine_not_built_or_not_as_expected_is_engine_missing",
        None,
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
    in_child("no_launch_files_is_files_missing", None, || {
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
    in_child("an_unknown_profile_is_an_error", None, || {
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
    in_child("an_unreadable_data_folder_is_disk", None, || {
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

#[test]
fn every_refusal_is_a_fixed_state_or_kind_without_its_paths() {
    let path = || PathBuf::from("/private/tmp/bmac-data/launch-files/mvk-angle/libEGL.dylib");
    let io = || io::Error::other("/private/tmp/bmac-data/game-running.json: denied");
    let cases = [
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
    ];
    for (error, expected) in cases {
        let reason = error.to_string();
        assert_eq!(shown(refusal(error)), expected, "{reason}");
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
    in_child(name, Some(fake_game()), ready_then_playing);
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
