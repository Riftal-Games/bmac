use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::apk::MANIFEST_ENTRY;
use crate::apk::extract::GAME_LIBRARY;

/// Removes a test's scratch folder when the test ends, passed or failed, and the per-run folder above it once it
/// is empty.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        if let Some(parent) = self.0.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

fn scratch(test: &str) -> Scratch {
    // Not `temp_dir()`: its path on macOS is long enough to push the client's socket past the 103-byte limit.
    let dir = Path::new("/tmp")
        .join(format!("bmac-launch-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    Scratch(fs::canonicalize(dir).unwrap())
}

/// A data folder and an engine folder with everything a 1.26.71.1 launch needs, and one profile, `p2`, named
/// "My World" on 1.26.71.1.
struct Setup {
    data: PathBuf,
    engine: PathBuf,
    _scratch: Scratch,
}

const ID: &str = "p2";
const NAME: &str = "My World";
const VERSION: &str = "1.26.71.1";

fn install(data: &Path, version: &str, libraries: &[&str]) {
    let folder = paths::versions_dir(data).join(version);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"game").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"manifest").unwrap();
    fs::create_dir_all(folder.join("assets/resource_packs")).unwrap();
    for name in libraries {
        fs::write(library.with_file_name(name), name.as_bytes()).unwrap();
    }
}

fn write_profiles(data: &Path, version: Option<&str>) {
    let version = version.map_or("null".to_owned(), |v| format!("\"{v}\""));
    fs::write(
        data.join(PROFILES_FILE),
        format!(
            "{{\"schema\":1,\"next_id\":3,\"profiles\":[\
             {{\"id\":\"p1\",\"name\":\"Default\",\"version\":null}},\
             {{\"id\":\"{ID}\",\"name\":\"{NAME}\",\"version\":{version}}}]}}"
        ),
    )
    .unwrap();
}

fn executable(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "#!/bin/sh\n").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn engine(root: &Path) -> PathBuf {
    let engine = root.join("core").join(core_commit());
    let client = engine.join(CLIENT);
    executable(&client);
    executable(&client.with_file_name(gamebundle::SIGN_IN_HELPER));
    fs::write(engine.join(BUILT_MARKER), b"").unwrap();
    engine
}

fn setup(test: &str) -> Setup {
    let scratch = scratch(test);
    let root = scratch.0.clone();
    let data = root.join("data");
    install(
        &data,
        VERSION,
        &["libmaesdk.so", "libc++_shared.so", "libfmod.so"],
    );
    install(&data, "1.26.0.2", &["libmaesdk.so"]);
    write_profiles(&data, Some(VERSION));
    for file in REQUIRED_LAUNCH_FILES {
        let path = data.join(LAUNCH_FILES_DIR).join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, file.as_bytes()).unwrap();
    }
    Setup {
        engine: engine(&root),
        data,
        _scratch: scratch,
    }
}

fn os(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn path_arg(path: &Path) -> OsString {
    path.as_os_str().to_owned()
}

fn refusal(setup: &Setup) -> String {
    plan(&setup.data, &setup.engine, ID)
        .unwrap_err()
        .to_string()
}

#[test]
fn the_engine_commit_is_the_one_core_lock_pins() {
    let commit = core_commit();
    assert_eq!(commit.len(), 40, "{commit:?}");
    assert!(
        commit
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    let lock = include_str!("../../../../core.lock");
    assert!(lock.lines().any(|line| line == format!("commit={commit}")));
}

#[test]
fn the_core_cache_is_bmacs_own_and_the_override_is_debug_only() {
    let home = Some(OsString::from("/Users/someone"));
    let default = PathBuf::from("/Users/someone/Library/Caches/bmac/core");
    for allow in [true, false] {
        assert_eq!(core_cache_from(None, home.clone(), allow).unwrap(), default);
        assert_eq!(
            core_cache_from(Some(OsString::new()), home.clone(), allow).unwrap(),
            default
        );
    }
    let override_dir = Some(OsString::from("/tmp/core-cache"));
    assert_eq!(
        core_cache_from(override_dir.clone(), home.clone(), true).unwrap(),
        PathBuf::from("/tmp/core-cache")
    );
    assert_eq!(
        core_cache_from(override_dir, home.clone(), false).unwrap(),
        default
    );
    assert!(core_cache_from(Some(OsString::from("rel")), home, true).is_err());
    assert!(core_cache_from(None, None, true).is_err());
}

#[test]
fn the_arguments_name_the_run_folder_profile_folders_title_and_mods() {
    let s = setup("argv");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    let mut expected = os(&["-dg"]);
    expected.push(path_arg(&s.data.join("game-run").join(VERSION)));
    expected.push("-dd".into());
    expected.push(path_arg(&s.data.join("profile-data").join(ID)));
    expected.push("-dc".into());
    expected.push(path_arg(&s.data.join("game-cache").join(ID)));
    expected.extend(os(&["-wt", NAME, "-ww", "1280", "-wh", "720", "-m"]));
    expected.push(path_arg(&s.data.join("launch-files/mods")));
    assert_eq!(launch.args(), expected.as_slice());
    assert_eq!(
        launch.executable(),
        gamebundle::bundle_dir(&s.data).join("Contents/MacOS/bmac")
    );
    assert_eq!(launch.working_dir(), s.data.join("profile-data").join(ID));
}

#[test]
fn the_profile_name_is_one_argument_even_with_spaces() {
    let s = setup("title");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    let title = launch.args().iter().position(|arg| arg == "-wt").unwrap();
    assert_eq!(launch.args()[title + 1], OsString::from(NAME));
}

#[test]
fn the_environment_moves_the_clients_folders_into_bmacs_and_sets_nothing_else() {
    let s = setup("env");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    assert_eq!(
        launch.env(),
        [
            ("XDG_DATA_HOME", s.data.join("game-xdg/data")),
            ("XDG_CACHE_HOME", s.data.join("game-xdg/cache")),
        ]
    );
    assert_eq!(launch.env_removed(), ["DYLD_*", "ANGLE_DEFAULT_PLATFORM"]);
    let log = open_log(&launch).unwrap();
    let command = launch.command(&log).unwrap();
    let envs: Vec<_> = command.get_envs().collect();
    assert!(envs.contains(&(
        OsStr::new("XDG_DATA_HOME"),
        Some(s.data.join("game-xdg/data").as_os_str())
    )));
    assert!(envs.contains(&(OsStr::new("ANGLE_DEFAULT_PLATFORM"), None)));
    assert_eq!(command.get_program(), launch.executable().as_os_str());
    assert_eq!(
        command.get_current_dir(),
        Some(s.data.join("profile-data").join(ID).as_path())
    );
}

#[test]
fn every_dyld_variable_the_launcher_has_is_removed_and_nothing_else() {
    let s = setup("dyld");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    let inherited = [
        "DYLD_LIBRARY_PATH",
        "DYLD_INSERT_LIBRARIES",
        "DYLD_FRAMEWORK_PATH",
        "DYLD_FALLBACK_LIBRARY_PATH",
        "PATH",
        "HOME",
        "MY_DYLD_NOTE",
    ];
    let command = launch.command_from(inherited.iter().map(OsString::from));
    let mut removed: Vec<_> = command
        .get_envs()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .collect();
    removed.sort();
    assert_eq!(
        removed,
        [
            "ANGLE_DEFAULT_PLATFORM",
            "DYLD_FALLBACK_LIBRARY_PATH",
            "DYLD_FRAMEWORK_PATH",
            "DYLD_INSERT_LIBRARIES",
            "DYLD_LIBRARY_PATH",
        ]
    );
}

#[test]
fn planning_writes_nothing() {
    let s = setup("dry");
    let listing = |dir: &Path| {
        let mut all = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap().flatten() {
                all.push(entry.path());
                if entry.file_type().unwrap().is_dir() {
                    stack.push(entry.path());
                }
            }
        }
        all.sort();
        all
    };
    let root = s.data.parent().unwrap().to_path_buf();
    let before = listing(&root);
    plan(&s.data, &s.engine, ID).unwrap();
    assert_eq!(listing(&root), before);
}

#[test]
fn prepare_builds_the_run_folder_from_links_with_the_substitute_library() {
    let s = setup("run-folder");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    prepare(&launch).unwrap();
    let version = paths::versions_dir(&s.data).join(VERSION);
    let run = s.data.join("game-run").join(VERSION);
    for entry in ["AndroidManifest.xml", "assets"] {
        assert_eq!(fs::read_link(run.join(entry)).unwrap(), version.join(entry));
    }
    for folder in ["lib", "lib/arm64-v8a"] {
        let meta = fs::symlink_metadata(run.join(folder)).unwrap();
        assert!(meta.is_dir() && !meta.is_symlink(), "{folder}");
    }
    let libs = run.join("lib/arm64-v8a");
    for file in ["libminecraftpe.so", "libc++_shared.so", "libfmod.so"] {
        assert_eq!(
            fs::read_link(libs.join(file)).unwrap(),
            version.join("lib/arm64-v8a").join(file)
        );
    }
    assert_eq!(
        fs::read_link(libs.join("libmaesdk.so")).unwrap(),
        paths::versions_dir(&s.data).join("1.26.0.2/lib/arm64-v8a/libmaesdk.so")
    );
    assert_eq!(
        fs::read(libs.join("libmaesdk.so")).unwrap(),
        b"libmaesdk.so"
    );
    let own = version.join("lib/arm64-v8a/libmaesdk.so");
    assert!(!fs::symlink_metadata(&own).unwrap().is_symlink());
    assert_eq!(fs::read(own).unwrap(), b"libmaesdk.so");
    for dir in [
        "profile-data/p2",
        "game-cache/p2",
        "game-xdg/data",
        "game-xdg/cache",
    ] {
        assert!(s.data.join(dir).is_dir(), "{dir}");
    }
    let exe = launch.executable();
    assert_eq!(
        fs::read_link(exe).unwrap(),
        fs::canonicalize(s.engine.join(CLIENT)).unwrap()
    );
}

#[test]
fn prepare_rebuilds_the_run_folder_each_time() {
    let s = setup("rebuild");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    prepare(&launch).unwrap();
    let run = s.data.join("game-run").join(VERSION);
    fs::write(run.join("stray"), b"").unwrap();
    let version_libs = paths::versions_dir(&s.data)
        .join(VERSION)
        .join("lib/arm64-v8a");
    fs::write(version_libs.join("libnew.so"), b"").unwrap();
    prepare(&launch).unwrap();
    assert!(fs::symlink_metadata(run.join("stray")).is_err());
    assert!(fs::read_link(run.join("lib/arm64-v8a/libnew.so")).is_ok());
    let leftovers: Vec<_> = fs::read_dir(s.data.join("game-run"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    assert_eq!(leftovers, [OsString::from(VERSION)]);
}

#[test]
fn prepare_links_the_graphics_set_beside_the_engine_once() {
    let s = setup("angle");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    let link = s.engine.join("build/Frameworks/mvk-angle");
    let target = s.data.join("launch-files/mvk-angle");
    prepare(&launch).unwrap();
    assert_eq!(fs::read_link(&link).unwrap(), target);
    prepare(&launch).unwrap();
    assert_eq!(fs::read_link(&link).unwrap(), target);

    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("/elsewhere/mvk-angle", &link).unwrap();
    prepare(&launch).unwrap();
    assert_eq!(fs::read_link(&link).unwrap(), target);
}

#[test]
fn prepare_leaves_a_real_graphics_folder_beside_the_engine_untouched() {
    let s = setup("angle-real");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    let real = s.engine.join("build/Frameworks/mvk-angle");
    fs::create_dir_all(&real).unwrap();
    fs::write(real.join("libEGL.dylib"), b"own").unwrap();
    prepare(&launch).unwrap();
    let meta = fs::symlink_metadata(&real).unwrap();
    assert!(meta.is_dir() && !meta.is_symlink());
    assert_eq!(fs::read(real.join("libEGL.dylib")).unwrap(), b"own");
}

#[test]
fn an_unknown_profile_is_refused_without_writing_a_profiles_file() {
    let s = setup("unknown");
    let error = plan(&s.data, &s.engine, "p9").unwrap_err();
    assert!(
        matches!(error, LaunchError::UnknownProfile { .. }),
        "{error}"
    );
    fs::remove_file(s.data.join(PROFILES_FILE)).unwrap();
    let error = plan(&s.data, &s.engine, "p1").unwrap_err();
    assert!(
        matches!(error, LaunchError::UnknownProfile { .. }),
        "{error}"
    );
    assert!(!s.data.join(PROFILES_FILE).exists());
}

#[test]
fn a_profile_with_no_version_is_refused() {
    let s = setup("no-version");
    write_profiles(&s.data, None);
    let message = refusal(&s);
    assert!(message.contains("has no game version"), "{message}");
    assert!(message.contains(NAME), "{message}");
}

#[test]
fn a_version_that_is_not_installed_is_refused() {
    let s = setup("not-installed");
    fs::remove_dir_all(paths::versions_dir(&s.data).join(VERSION)).unwrap();
    let message = refusal(&s);
    assert!(message.contains("1.26.71.1 is not installed"), "{message}");
}

#[test]
fn a_version_with_no_recipe_is_refused() {
    let s = setup("no-recipe");
    install(&s.data, "1.21.72.01", &[]);
    write_profiles(&s.data, Some("1.21.72.01"));
    let message = refusal(&s);
    assert!(
        message.contains("no launch recipe for 1.21.72.01"),
        "{message}"
    );
}

#[test]
fn an_engine_that_is_not_built_is_refused() {
    let s = setup("not-built");
    fs::remove_file(s.engine.join(BUILT_MARKER)).unwrap();
    let message = refusal(&s);
    assert!(message.contains("is not built"), "{message}");
    assert!(message.contains(&core_commit()[..7]), "{message}");
    assert!(message.contains("just core"), "{message}");

    fs::write(s.engine.join(BUILT_MARKER), b"").unwrap();
    fs::remove_file(s.engine.join(CLIENT)).unwrap();
    let message = refusal(&s);
    assert!(message.contains("is not built"), "{message}");
}

#[test]
fn an_engine_without_the_sign_in_window_is_refused_before_anything_is_written() {
    let s = setup("no-helper");
    let helper = s
        .engine
        .join(CLIENT)
        .with_file_name(gamebundle::SIGN_IN_HELPER);
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o644)).unwrap();
    let error = plan(&s.data, &s.engine, ID).unwrap_err();
    assert!(
        matches!(error, LaunchError::SignInHelperMissing { .. }),
        "{error}"
    );
    fs::remove_file(&helper).unwrap();
    let message = refusal(&s);
    assert!(message.contains("mcpelauncher-webview"), "{message}");
    assert!(message.contains("just core"), "{message}");
    for dir in ["profile-data", "game-run", "game-xdg", "game-app.noindex"] {
        assert!(!s.data.join(dir).exists(), "{dir}");
    }
}

#[test]
fn each_missing_launch_file_is_refused_by_name() {
    let s = setup("missing");
    for file in REQUIRED_LAUNCH_FILES {
        let path = s.data.join(LAUNCH_FILES_DIR).join(file);
        fs::rename(&path, path.with_extension("away")).unwrap();
        let message = refusal(&s);
        assert!(
            message.contains(&format!("launch-files/{file} is missing")),
            "{file}: {message}"
        );
        assert!(message.contains("M1-launch-files.md"), "{message}");
        assert!(!message.contains(&*s.data.to_string_lossy()), "{message}");
        fs::rename(path.with_extension("away"), &path).unwrap();
    }
}

#[test]
fn a_missing_substitute_library_is_refused_by_name() {
    let s = setup("missing-substitute");
    fs::remove_dir_all(paths::versions_dir(&s.data).join("1.26.0.2")).unwrap();
    let message = refusal(&s);
    assert!(
        message.contains("versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so is missing"),
        "{message}"
    );
}

#[test]
fn a_patch_folder_the_mod_would_copy_into_the_game_is_refused() {
    let s = setup("stray-patches");
    fs::create_dir_all(s.data.join("launch-files/mods/patches/v1.26.0.2")).unwrap();
    let message = refusal(&s);
    assert!(
        message.contains("launch-files/mods/patches/v1.26.0.2"),
        "{message}"
    );
}

#[test]
fn a_socket_path_of_103_bytes_is_allowed_and_104_refused() {
    let s = setup("socket-edge");
    let root = s.data.parent().unwrap().to_path_buf();
    let suffix = socket_path(Path::new("")).as_os_str().len() + 1;
    let mut current = s.data.clone();
    for (bytes, allowed) in [(SOCKET_PATH_MAX, true), (SOCKET_PATH_MAX + 1, false)] {
        let name_len = bytes - suffix - root.as_os_str().len() - 1;
        let data = root.join("d".repeat(name_len));
        fs::rename(&current, &data).unwrap();
        current = data.clone();
        assert_eq!(socket_path(&data).as_os_str().len(), bytes);
        let planned = plan(&data, &s.engine, ID);
        if allowed {
            assert!(planned.is_ok(), "{bytes} bytes: {:?}", planned.err());
        } else {
            let error = planned.unwrap_err();
            assert!(
                matches!(error, LaunchError::SocketPathTooLong { bytes: 104 }),
                "{error}"
            );
        }
    }
}

#[test]
fn a_socket_path_longer_than_macos_allows_is_refused() {
    let s = setup("socket");
    let deep = s.data.with_file_name("x".repeat(60));
    fs::rename(&s.data, &deep).unwrap();
    let error = plan(&deep, &s.engine, ID).unwrap_err();
    assert!(
        matches!(error, LaunchError::SocketPathTooLong { .. }),
        "{error}"
    );
    assert!(error.to_string().contains("103"), "{error}");
}

#[test]
fn each_launch_gets_its_own_log_under_the_profiles_folder_in_logs() {
    let s = setup("log");
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    let first = open_log(&launch).unwrap();
    let second = open_log(&launch).unwrap();
    let dir = s.data.join("logs").join(ID);
    for log in [&first, &second] {
        assert_eq!(log.path().parent(), Some(dir.as_path()));
        let name = log.path().file_name().unwrap().to_str().unwrap();
        assert!(name.ends_with(".log"), "{name}");
        assert!(log.path().is_file());
    }
    assert_ne!(first.path(), second.path());
    let command = launch.command(&first).unwrap();
    assert_eq!(command.get_program(), launch.executable().as_os_str());
    assert_eq!(command.get_current_dir(), Some(launch.working_dir()));
}

#[test]
fn a_logs_folder_that_cannot_be_written_refuses_the_launch() {
    let s = setup("log-refused");
    fs::write(s.data.join("logs"), b"").unwrap();
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    let error = open_log(&launch).unwrap_err().to_string();
    assert!(
        error.starts_with(&format!(
            "could not write {}",
            s.data.join("logs").display()
        )),
        "{error}"
    );
}

#[test]
fn a_linked_logs_folder_refuses_the_launch_and_writes_nothing_through_it() {
    let s = setup("log-linked");
    let elsewhere = s.data.with_file_name("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, s.data.join("logs")).unwrap();
    let launch = plan(&s.data, &s.engine, ID).unwrap();
    let error = open_log(&launch).unwrap_err().to_string();
    assert_eq!(
        error,
        format!(
            "{} is a symbolic link; bmac keeps game logs only in a real folder",
            s.data.join("logs").display()
        )
    );
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
}
