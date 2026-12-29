use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::recipe::{self, Expect, Location, Recipe};
use super::*;
use crate::apk::MANIFEST_ENTRY;
use crate::apk::extract::GAME_LIBRARY;

/// Removes a test's scratch folder when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(test: &str) -> Scratch {
    // Not `temp_dir()`: its path on macOS is long enough to push the client's socket past the 103-byte limit.
    let dir = Path::new("/tmp").join(format!("bmac-launch-{}-{test}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    Scratch(fs::canonicalize(dir).unwrap())
}

#[test]
fn a_scratch_folder_can_be_made_while_other_tests_remove_theirs() {
    std::thread::scope(|threads| {
        for worker in 0..4 {
            threads.spawn(move || {
                for round in 0..100 {
                    let s = scratch(&format!("race-{worker}-{round}"));
                    let dir = s.0.clone();
                    assert!(dir.is_dir());
                    drop(s);
                    assert!(!dir.exists());
                }
            });
        }
    });
}

/// A data folder and an engine folder with everything a 1.26.71.1 launch needs, and one profile, `p2`, named
/// "My World" on 1.26.71.1. `recipes` is the built-in recipes with the hashes and sizes of the fixture files.
struct Setup {
    data: PathBuf,
    engine: PathBuf,
    recipes: Vec<Recipe>,
    _scratch: Scratch,
}

impl Setup {
    fn plan(&self) -> Result<Launch, LaunchError> {
        self.plan_at(&self.data, ID)
    }

    fn plan_at(&self, data: &Path, id: &str) -> Result<Launch, LaunchError> {
        plan_with(data, &self.engine, id, &self.recipes)
    }

    fn check(&self, id: &str) -> Result<Launch, LaunchError> {
        check_with(&self.data, &self.engine, id, &self.recipes)
    }
}

const MOD: &str = "mods/libmcpelauncher-updates.so";

/// Where 1.26.71.1's recipe takes 1.26.0.2's `libmaesdk.so` from, under the data folder.
const SUBSTITUTE: &str = "launch-files/substitutes/1.26.0.2/libmaesdk.so";
const SUBSTITUTE_BYTES: &[u8] = b"libmaesdk.so from 1.26.0.2";

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `shasum -a 256` lines for each file the built-in recipes check by hash, as found under `data`.
fn fixture_hashes(data: &Path) -> String {
    recipe::builtin()
        .iter()
        .flat_map(|recipe| &recipe.files)
        .map(|file| {
            let bytes = fs::read(data.join(file.relative())).unwrap();
            format!("{}  {}\n", sha256_hex(&bytes), file.relative().display())
        })
        .collect()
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
    let substitute = data.join(SUBSTITUTE);
    fs::create_dir_all(substitute.parent().unwrap()).unwrap();
    fs::write(substitute, SUBSTITUTE_BYTES).unwrap();
    write_profiles(&data, Some(VERSION));
    for file in REQUIRED_LAUNCH_FILES {
        let path = data.join(LAUNCH_FILES_DIR).join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, file.as_bytes()).unwrap();
    }
    let mut recipes = recipe::with_hashes(recipe::builtin(), &fixture_hashes(&data)).unwrap();
    for file in recipes.iter_mut().flat_map(|recipe| &mut recipe.files) {
        let actual = fs::metadata(data.join(file.relative())).unwrap().len();
        let Expect::Sha256 { size, .. } = &mut file.expect;
        *size = Some(actual);
    }
    Setup {
        engine: engine(&root),
        data,
        recipes,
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
    setup.plan().unwrap_err().to_string()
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
    let launch = s.plan().unwrap();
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
fn the_window_opens_at_the_size_saved_in_the_profile() {
    let s = setup("window");
    let size = profiles::WindowSize::new(1600, 900).unwrap();
    profiles::set_window(&s.data, ID, Some(size)).unwrap();
    let launch = s.plan().unwrap();
    let width = launch.args().iter().position(|arg| arg == "-ww").unwrap();
    assert_eq!(
        launch.args()[width..width + 4],
        os(&["-ww", "1600", "-wh", "900"])
    );
}

#[test]
fn the_profile_name_is_one_argument_even_with_spaces() {
    let s = setup("title");
    let launch = s.plan().unwrap();
    let title = launch.args().iter().position(|arg| arg == "-wt").unwrap();
    assert_eq!(launch.args()[title + 1], OsString::from(NAME));
}

#[test]
fn the_environment_moves_the_clients_folders_into_bmacs_and_sets_nothing_else() {
    let s = setup("env");
    let launch = s.plan().unwrap();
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
    let launch = s.plan().unwrap();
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
    s.plan().unwrap();
    assert_eq!(listing(&root), before);
}

#[test]
fn prepare_builds_the_run_folder_from_links_with_the_substitute_library() {
    let s = setup("run-folder");
    let launch = s.plan().unwrap();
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
        s.data.join(SUBSTITUTE)
    );
    assert_eq!(
        fs::read(libs.join("libmaesdk.so")).unwrap(),
        SUBSTITUTE_BYTES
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
    let launch = s.plan().unwrap();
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
    let launch = s.plan().unwrap();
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
fn a_real_graphics_folder_beside_the_engine_is_refused_unnamed_and_left_untouched() {
    let s = setup("angle-real");
    let launch = s.plan().unwrap();
    let real = s.engine.join("build/Frameworks/mvk-angle");
    fs::create_dir_all(&real).unwrap();
    fs::write(real.join("libEGL.dylib"), b"own").unwrap();
    let error = s.plan().unwrap_err();
    assert!(
        matches!(error, LaunchError::UncheckedGraphicsFolder),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(message.contains("own graphics folder"), "{message}");
    assert!(message.contains("not checked"), "{message}");
    assert!(!message.contains('/'), "{message}");
    assert!(matches!(
        prepare(&launch),
        Err(LaunchError::UncheckedGraphicsFolder)
    ));
    let meta = fs::symlink_metadata(&real).unwrap();
    assert!(meta.is_dir() && !meta.is_symlink());
    assert_eq!(fs::read(real.join("libEGL.dylib")).unwrap(), b"own");
}

#[test]
fn an_unknown_profile_is_refused_without_writing_a_profiles_file() {
    let s = setup("unknown");
    let error = s.plan_at(&s.data, "p9").unwrap_err();
    assert!(
        matches!(error, LaunchError::UnknownProfile { .. }),
        "{error}"
    );
    fs::remove_file(s.data.join(PROFILES_FILE)).unwrap();
    let error = s.plan_at(&s.data, "p1").unwrap_err();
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
    let error = s.plan().unwrap_err();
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

/// Each file 1.26.71.1's recipe needs, under the data folder, with the role and file name a refusal names.
const NEEDED: [(&str, &str, &str); 7] = [
    (
        "launch-files/mvk-angle/libEGL.dylib",
        "graphics",
        "libEGL.dylib",
    ),
    (
        "launch-files/mvk-angle/libGLESv2.dylib",
        "graphics",
        "libGLESv2.dylib",
    ),
    (
        "launch-files/mvk-angle/libMoltenVK.dylib",
        "graphics",
        "libMoltenVK.dylib",
    ),
    (
        "launch-files/mvk-angle/MoltenVK_icd.json",
        "graphics",
        "MoltenVK_icd.json",
    ),
    (
        "launch-files/mods/libmcpelauncher-updates.so",
        "compatibility mod",
        "libmcpelauncher-updates.so",
    ),
    (
        "launch-files/mods/patches/libPlayFabMultiplayer.so",
        "PlayFab",
        "libPlayFabMultiplayer.so",
    ),
    (SUBSTITUTE, "libmaesdk from 1.26.0.2", "libmaesdk.so"),
];

const PLAYFAB: &str = "launch-files/mods/patches/libPlayFabMultiplayer.so";

#[test]
fn each_missing_launch_file_is_refused_by_role_never_by_path() {
    let s = setup("missing");
    for (relative, role, name) in NEEDED {
        let path = s.data.join(relative);
        fs::rename(&path, path.with_extension("away")).unwrap();
        let error = s.plan().unwrap_err();
        assert!(
            matches!(&error, LaunchError::MissingFile { role: r, file } if r.to_string() == role && *file == name),
            "{relative}: {error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!("a launch file is missing: {role} ({name}); run \"bmac launch-files fetch\"")
        );
        fs::rename(path.with_extension("away"), &path).unwrap();
    }
    s.plan().unwrap();
}

#[test]
fn a_missing_substitute_folder_is_refused_by_role() {
    let s = setup("missing-substitute");
    fs::remove_dir_all(s.data.join("launch-files/substitutes/1.26.0.2")).unwrap();
    assert_eq!(
        refusal(&s),
        "a launch file is missing: libmaesdk from 1.26.0.2 (libmaesdk.so); run \"bmac launch-files fetch\""
    );
}

#[test]
fn the_substitute_needs_no_installed_version_it_comes_from() {
    let s = setup("no-substitute-version");
    assert!(!paths::versions_dir(&s.data).join("1.26.0.2").exists());
    let launch = s.check(ID).unwrap();
    assert_eq!(
        launch.substitutes,
        [("libmaesdk.so".to_owned(), s.data.join(SUBSTITUTE))]
    );
}

#[test]
fn an_installed_version_does_not_stand_in_for_its_substitute() {
    let s = setup("substitute-in-version");
    fs::remove_file(s.data.join(SUBSTITUTE)).unwrap();
    install(&s.data, "1.26.0.2", &["libmaesdk.so"]);
    fs::write(
        paths::versions_dir(&s.data).join("1.26.0.2/lib/arm64-v8a/libmaesdk.so"),
        SUBSTITUTE_BYTES,
    )
    .unwrap();
    assert_eq!(
        refusal(&s),
        "a launch file is missing: libmaesdk from 1.26.0.2 (libmaesdk.so); run \"bmac launch-files fetch\""
    );
}

#[test]
fn each_hashed_file_of_another_build_is_refused_by_role_never_by_path() {
    let s = setup("wrong-build");
    for (relative, role, name) in NEEDED {
        let path = s.data.join(relative);
        let original = fs::read(&path).unwrap();
        let mut changed = original.clone();
        changed[0] ^= 1;
        fs::write(&path, &changed).unwrap();
        let error = s.plan().unwrap_err();
        assert!(
            matches!(&error, LaunchError::WrongBuild { role: r, file } if r.to_string() == role && *file == name),
            "{relative}: {error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!(
                "a launch file is not the expected build: {role} ({name}); run \"bmac launch-files fetch\""
            )
        );
        fs::write(&path, original).unwrap();
    }
    s.plan().unwrap();
}

#[test]
fn a_missing_file_is_reported_before_another_files_wrong_build() {
    let s = setup("missing-first");
    fs::write(s.data.join(NEEDED[0].0), b"another build").unwrap();
    fs::remove_file(s.data.join(PLAYFAB)).unwrap();
    assert!(matches!(
        s.plan().unwrap_err(),
        LaunchError::MissingFile {
            role: Role::PlayFab,
            ..
        }
    ));
}

/// The start of an arm64 shared library's ELF header, up to and including `e_machine`.
const ARM64_ELF: [u8; 20] = [
    0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 183, 0,
];

#[test]
fn the_built_in_recipe_refuses_any_mod_but_the_release_build() {
    let s = setup("mod");
    // The fixture hashes for every file but the mod, which keeps the built-in recipe's.
    let mut recipes = s.recipes.clone();
    for file in recipes.iter_mut().flat_map(|recipe| &mut recipe.files) {
        if file.role == Role::CompatibilityMod {
            file.expect = Expect::Sha256 {
                hex: recipe::COMPAT_MOD_SHA256.to_owned(),
                size: Some(recipe::COMPAT_MOD_SIZE),
            };
        }
    }
    let path = s.data.join(LAUNCH_FILES_DIR).join(MOD);
    // An arm64 library of the release's size, as S-11's copy or a local rebuild could be: the header alone no
    // longer passes.
    let mut rebuild = vec![0u8; usize::try_from(recipe::COMPAT_MOD_SIZE).unwrap()];
    rebuild[..ARM64_ELF.len()].copy_from_slice(&ARM64_ELF);
    for (case, bytes) in [
        ("same size, another build", rebuild),
        ("another size", [&ARM64_ELF[..], b"S-11"].concat()),
    ] {
        fs::write(&path, bytes).unwrap();
        let error = plan_with(&s.data, &s.engine, ID, &recipes).unwrap_err();
        assert!(
            matches!(
                error,
                LaunchError::WrongBuild {
                    role: Role::CompatibilityMod,
                    file: "libmcpelauncher-updates.so"
                }
            ),
            "{case}: {error:?}"
        );
        assert_eq!(
            error.to_string(),
            "a launch file is not the expected build: compatibility mod (libmcpelauncher-updates.so); run \"bmac launch-files \
             fetch\"",
            "{case}"
        );
    }
}

/// Makes `path` unreadable until the guard is dropped, so a failed test leaves a scratch folder it can delete.
struct Unreadable(PathBuf);

impl Unreadable {
    fn new(path: PathBuf) -> Self {
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        Self(path)
    }
}

impl Drop for Unreadable {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o644));
    }
}

#[test]
fn a_hashed_file_of_another_size_is_another_build_without_being_read() {
    let s = setup("wrong-size");
    let path = s.data.join(PLAYFAB);
    fs::write(&path, b"PlayFab 1.9.0, a longer file").unwrap();
    let _unreadable = Unreadable::new(path);
    assert!(matches!(
        s.plan().unwrap_err(),
        LaunchError::WrongBuild {
            role: Role::PlayFab,
            file: "libPlayFabMultiplayer.so"
        }
    ));
}

#[test]
fn a_launch_file_that_cannot_be_read_is_refused_by_role_never_by_path() {
    let s = setup("unreadable");
    let path = s.data.join(PLAYFAB);
    let _unreadable = Unreadable::new(path);
    let error = s.plan().unwrap_err();
    assert!(
        matches!(
            &error,
            LaunchError::UnreadableFile {
                role: Role::PlayFab,
                file: "libPlayFabMultiplayer.so",
                source
            } if source.kind() == io::ErrorKind::PermissionDenied
        ),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(
        message.starts_with("could not read a launch file: PlayFab (libPlayFabMultiplayer.so): "),
        "{message}"
    );
    assert!(!message.contains('/'), "{message}");
}

#[test]
fn a_launch_file_that_is_a_folder_is_missing() {
    let s = setup("folder");
    let path = s.data.join(PLAYFAB);
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(matches!(
        s.plan().unwrap_err(),
        LaunchError::MissingFile {
            role: Role::PlayFab,
            ..
        }
    ));
}

#[test]
fn the_built_in_recipe_checks_the_documented_files() {
    let recipes = recipe::builtin();
    assert_eq!(
        recipes.iter().map(|r| r.version).collect::<Vec<_>>(),
        [VERSION]
    );
    let launch_files: Vec<_> = recipes[0]
        .files
        .iter()
        .filter_map(|file| match file.location {
            Location::LaunchFiles(path) => Some(path),
            Location::Substitute { .. } => None,
        })
        .collect();
    assert_eq!(launch_files, REQUIRED_LAUNCH_FILES);
    let hashes = [
        (recipe::LIBEGL_SHA256, recipe::LIBEGL_SIZE),
        (recipe::LIBGLESV2_SHA256, recipe::LIBGLESV2_SIZE),
        (recipe::LIBMOLTENVK_SHA256, recipe::LIBMOLTENVK_SIZE),
        (recipe::MOLTENVK_ICD_SHA256, recipe::MOLTENVK_ICD_SIZE),
        (recipe::COMPAT_MOD_SHA256, recipe::COMPAT_MOD_SIZE),
        (recipe::PLAYFAB_SHA256, recipe::PLAYFAB_SIZE),
        (
            recipe::LIBMAESDK_1_26_0_2_SHA256,
            recipe::LIBMAESDK_1_26_0_2_SIZE,
        ),
    ];
    let expected: Vec<(String, String, Expect)> = NEEDED
        .iter()
        .zip(hashes)
        .map(|((path, role, _), (hex, size))| {
            let expect = Expect::Sha256 {
                hex: hex.to_owned(),
                size: Some(size),
            };
            ((*path).to_owned(), (*role).to_owned(), expect)
        })
        .collect();
    let actual: Vec<(String, String, Expect)> = recipes[0]
        .files
        .iter()
        .map(|file| {
            (
                file.relative().display().to_string(),
                file.role.to_string(),
                file.expect.clone(),
            )
        })
        .collect();
    assert_eq!(actual, expected);
}

/// Each hash constant cites the doc that records it, which must still hold it.
#[test]
fn each_hash_is_the_one_its_doc_records() {
    let latest_release = include_str!("../../../../docs/upstream/latest-release.md");
    let latest_release_run = include_str!("../../../../docs/upstream/latest-release-run.md");
    for hash in [
        recipe::LIBEGL_SHA256,
        recipe::LIBGLESV2_SHA256,
        recipe::LIBMOLTENVK_SHA256,
        recipe::MOLTENVK_ICD_SHA256,
    ] {
        assert!(latest_release.contains(&format!("`{hash}`")), "{hash}");
    }
    for hash in [recipe::PLAYFAB_SHA256, recipe::LIBMAESDK_1_26_0_2_SHA256] {
        assert!(latest_release_run.contains(&format!("`{hash}`")), "{hash}");
    }
    let compat_mod = include_str!("../../../../docs/upstream/compat-mod.md");
    let release = &compat_mod[compat_mod.find("## Release `bmac-1`").unwrap()..];
    assert!(
        release.contains(&format!("| sha256 | `{}` |", recipe::COMPAT_MOD_SHA256)),
        "{release}"
    );
    assert!(release.contains("| Size | 1,002,672 bytes |"), "{release}");
    assert_eq!(recipe::COMPAT_MOD_SIZE, 1_002_672);
}

#[test]
fn the_hash_override_replaces_named_hashes_and_refuses_anything_else() {
    let hex = "ab".repeat(32);
    let recipes = recipe::with_hashes(recipe::builtin(), &format!("{hex}  {PLAYFAB}\n\n")).unwrap();
    let playfab = recipes[0]
        .files
        .iter()
        .find(|file| file.role == Role::PlayFab)
        .unwrap();
    assert_eq!(
        playfab.expect,
        Expect::Sha256 {
            hex: hex.clone(),
            size: None
        }
    );
    assert_eq!(
        recipes[0].files[0].expect,
        Expect::Sha256 {
            hex: recipe::LIBEGL_SHA256.to_owned(),
            size: Some(recipe::LIBEGL_SIZE)
        }
    );
    let with_mod =
        recipe::with_hashes(recipe::builtin(), &format!("{hex}  launch-files/{MOD}\n")).unwrap();
    let compat_mod = with_mod[0]
        .files
        .iter()
        .find(|file| file.role == Role::CompatibilityMod)
        .unwrap();
    assert_eq!(
        compat_mod.expect,
        Expect::Sha256 {
            hex: hex.clone(),
            size: None
        }
    );
    let egl = NEEDED[0].0;
    for (bad, why) in [
        (format!("{hex} {egl}"), "is not"),
        (format!("{}  {egl}", "AB".repeat(32)), "lowercase"),
        (format!("{}  {egl}", "ab".repeat(31)), "lowercase"),
        (format!("{hex}  launch-files/mods/{MOD}"), "no recipe"),
        (format!("{hex}  launch-files/elsewhere.so"), "no recipe"),
    ] {
        let error = recipe::with_hashes(recipe::builtin(), &bad).unwrap_err();
        assert!(error.contains(why), "{bad}: {error}");
    }
}

#[test]
fn the_hash_override_is_debug_only_and_absolute() {
    let s = setup("override");
    let file = s.data.join("hashes.txt");
    fs::write(&file, fixture_hashes(&s.data)).unwrap();
    let file = Some(file.into_os_string());
    assert_eq!(
        recipe::recipes_from(file.clone(), true).unwrap(),
        recipe::with_hashes(recipe::builtin(), &fixture_hashes(&s.data)).unwrap()
    );
    assert_eq!(
        recipe::recipes_from(file, false).unwrap(),
        recipe::builtin()
    );
    assert_eq!(recipe::recipes_from(None, true).unwrap(), recipe::builtin());
    let relative = recipe::recipes_from(Some("hashes.txt".into()), true).unwrap_err();
    assert!(
        matches!(relative, LaunchError::BadHashOverride { .. }),
        "{relative}"
    );
    let missing = recipe::recipes_from(Some(s.data.join("none.txt").into()), true).unwrap_err();
    assert!(
        missing
            .to_string()
            .starts_with("could not use BMAC_LAUNCH_HASHES"),
        "{missing}"
    );
}

#[test]
fn the_fixture_files_fail_the_built_in_hashes() {
    let s = setup("built-in");
    let error = plan_with(&s.data, &s.engine, ID, &recipe::builtin()).unwrap_err();
    assert!(
        matches!(
            error,
            LaunchError::WrongBuild {
                role: Role::Graphics,
                file: "libEGL.dylib"
            }
        ),
        "{error:?}"
    );
}

#[test]
fn check_is_ready_when_the_launch_could_start() {
    let s = setup("check-ready");
    assert_eq!(s.check(ID).unwrap(), s.plan().unwrap());
}

#[test]
fn check_gives_each_reason_a_launch_cannot_start() {
    let s = setup("check-reasons");
    write_profiles(&s.data, None);
    assert!(matches!(s.check(ID), Err(LaunchError::NoVersion { .. })));

    write_profiles(&s.data, Some("1.26.99.1"));
    assert!(matches!(s.check(ID), Err(LaunchError::NotInstalled { .. })));

    install(&s.data, "1.21.72.01", &[]);
    write_profiles(&s.data, Some("1.21.72.01"));
    assert!(matches!(s.check(ID), Err(LaunchError::NoRecipe { .. })));

    write_profiles(&s.data, Some(VERSION));
    fs::remove_file(s.engine.join(BUILT_MARKER)).unwrap();
    assert!(matches!(
        s.check(ID),
        Err(LaunchError::EngineNotBuilt { .. })
    ));
    fs::write(s.engine.join(BUILT_MARKER), b"").unwrap();

    let playfab = s.data.join(PLAYFAB);
    fs::rename(&playfab, playfab.with_extension("away")).unwrap();
    assert!(matches!(
        s.check(ID),
        Err(LaunchError::MissingFile {
            role: Role::PlayFab,
            ..
        })
    ));
    fs::write(&playfab, b"PlayFab 1.9.0").unwrap();
    assert!(matches!(
        s.check(ID),
        Err(LaunchError::WrongBuild {
            role: Role::PlayFab,
            ..
        })
    ));
    fs::rename(playfab.with_extension("away"), &playfab).unwrap();
    s.check(ID).unwrap();
}

/// A game for the profile `p1`: the helper bundle's executable linked to `/bin/sleep`, so the process runs the
/// bundle's executable as a launch's game does.
fn sleeping_game(data: &Path) -> Playing {
    let executable = gamebundle::Part::Executable.path(&gamebundle::bundle_dir(data));
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("/bin/sleep", &executable).unwrap();
    let mut command = Command::new(executable);
    command.arg("30");
    claim(data)
        .unwrap()
        .start_command(
            data,
            command,
            "p1",
            &data.join("logs/p1/20261219T153012Z.log"),
            Duration::from_millis(500),
        )
        .unwrap()
}

#[test]
fn check_names_the_profile_whose_game_runs_before_reading_any_launch_file() {
    let s = setup("check-playing");
    let game = sleeping_game(&s.data);
    fs::remove_file(s.data.join(PLAYFAB)).unwrap();
    let error = s.check(ID).unwrap_err();
    assert!(
        matches!(&error, LaunchError::Playing { profile } if profile == "p1"),
        "{error:?}"
    );
    assert!(matches!(s.check("p9"), Err(LaunchError::Playing { .. })));
    game.stop().unwrap();
    assert!(matches!(
        s.check(ID),
        Err(LaunchError::MissingFile {
            role: Role::PlayFab,
            ..
        })
    ));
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
        let planned = s.plan_at(&data, ID);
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
    let error = s.plan_at(&deep, ID).unwrap_err();
    assert!(
        matches!(error, LaunchError::SocketPathTooLong { .. }),
        "{error}"
    );
    assert!(error.to_string().contains("103"), "{error}");
}

#[test]
fn each_launch_gets_its_own_log_under_the_profiles_folder_in_logs() {
    let s = setup("log");
    let launch = s.plan().unwrap();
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
    let launch = s.plan().unwrap();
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
    let launch = s.plan().unwrap();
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

#[test]
fn an_input_socket_adds_its_two_arguments_at_the_end_and_changes_nothing_else() {
    let s = setup("input-socket");
    let socket = s.data.with_file_name("in.sock");
    let without = s.plan().unwrap();
    let with = s
        .plan()
        .unwrap()
        .with_input_socket(&InputSocket::new(&socket).unwrap());
    let mut expected = without.args().to_vec();
    expected.extend([OsString::from("--input-socket"), path_arg(&socket)]);
    assert_eq!(with.args(), expected);
    assert_eq!(
        Launch {
            args: without.args.clone(),
            ..with
        },
        without
    );
    assert!(!socket.exists());
}

#[test]
fn an_input_socket_path_of_103_bytes_is_allowed_and_104_refused() {
    let s = setup("input-socket-edge");
    let root = s.data.parent().unwrap();
    let path = |bytes: usize| root.join("s".repeat(bytes - root.as_os_str().len() - 1));
    assert_eq!(path(103).as_os_str().len(), 103);
    assert!(InputSocket::new(&path(103)).is_ok());
    assert_eq!(
        InputSocket::new(&path(104)),
        Err(InputSocketError::TooLong { bytes: 104 })
    );
}

#[test]
fn an_input_socket_path_that_is_relative_or_taken_is_refused() {
    let s = setup("input-socket-refused");
    for relative in ["in.sock", "./in.sock", ""] {
        assert_eq!(
            InputSocket::new(Path::new(relative)),
            Err(InputSocketError::Relative),
            "{relative:?}"
        );
    }
    let link = s.data.with_file_name("link-to-nowhere");
    symlink("nowhere", &link).unwrap();
    let file = s.data.with_file_name("line\nbreak");
    fs::write(&file, b"").unwrap();
    for taken in [&s.data, &link, &file] {
        let error = InputSocket::new(taken).unwrap_err();
        assert_eq!(error, InputSocketError::Exists(taken.clone()));
        assert_eq!(error.to_string().lines().count(), 1, "{error}");
    }
}

/// A compiled program, as a stand-in must be.
const COMPILED: &str = "/bin/sleep";

/// `client` as a stand-in whose launch files are not checked.
fn unchecked(client: impl Into<PathBuf>) -> Option<StandIn> {
    Some(StandIn {
        client: client.into(),
        checks_files: false,
    })
}

/// A `/bin/sh` stand-in that writes its arguments, its `XDG_*` variables and its working folder to `record`, one
/// per line, prints a line, and exits 0.
fn recording_stand_in(dir: &Path, record: &Path) -> PathBuf {
    let path = dir.join("stand-in");
    fs::write(
        &path,
        format!(
            "#!/bin/sh\nout={}\nfor arg in \"$@\"; do echo \"arg $arg\" >> \"$out\"; done\n\
             echo \"env XDG_DATA_HOME=$XDG_DATA_HOME\" >> \"$out\"\n\
             echo \"env XDG_CACHE_HOME=$XDG_CACHE_HOME\" >> \"$out\"\n\
             echo \"cwd $(pwd -P)\" >> \"$out\"\necho 'Loaded Minecraft library'\n",
            record.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn the_stand_in_override_is_debug_only_absolute_and_unset_when_empty() {
    let value = || Some(OsString::from("/opt/fake_game"));
    assert_eq!(
        stand_in_from(value(), None, true).unwrap(),
        unchecked("/opt/fake_game")
    );
    assert_eq!(stand_in_from(value(), None, false).unwrap(), None);
    assert_eq!(
        stand_in_from(Some(OsString::new()), None, true).unwrap(),
        None
    );
    assert_eq!(stand_in_from(None, None, true).unwrap(), None);
    assert!(matches!(
        stand_in_from(Some(OsString::from("fake_game")), None, true),
        Err(LaunchError::RelativeGameClient)
    ));
    assert!(matches!(
        stand_in_from(Some(OsString::from("fake_game")), None, false),
        Ok(None)
    ));
}

#[test]
fn the_file_check_is_for_a_stand_in_in_a_debug_build_with_the_value_1_only() {
    let client = || Some(OsString::from("/opt/fake_game"));
    let checks = |value: &str| {
        stand_in_from(client(), Some(OsString::from(value)), true)
            .unwrap()
            .unwrap()
            .checks_files
    };
    assert!(checks("1"));
    for other in ["", "0", "true"] {
        assert!(!checks(other), "{other:?}");
    }
    let one = || Some(OsString::from("1"));
    assert_eq!(stand_in_from(client(), one(), false).unwrap(), None);
    assert_eq!(stand_in_from(None, one(), true).unwrap(), None);
}

#[test]
fn a_stand_in_is_ready_without_the_engine_a_recipe_or_the_launch_files() {
    let s = setup("stand-in-ready");
    let client = PathBuf::from(COMPILED);
    fs::remove_dir_all(&s.engine).unwrap();
    fs::remove_dir_all(s.data.join(LAUNCH_FILES_DIR)).unwrap();
    install(&s.data, "1.21.72.01", &[]);
    write_profiles(&s.data, Some("1.21.72.01"));
    let launch = check_for(&s.data, &s.engine, ID, unchecked(client.clone())).unwrap();
    assert_eq!(launch.executable(), client);
    assert!(matches!(s.check(ID), Err(LaunchError::NoRecipe { .. })));
}

#[test]
fn a_stand_in_that_checks_files_refuses_each_as_the_engines_launch_does() {
    let s = setup("stand-in-files");
    let plan = || {
        plan_stand_in(&s.data, ID, PathBuf::from(COMPILED), || {
            Ok(s.recipes.clone())
        })
    };
    let refused = |expected: fn(&LaunchError) -> bool| {
        let error = plan().unwrap_err();
        assert!(expected(&error), "{error:?}");
        assert_eq!(error.to_string(), refusal(&s));
    };
    plan().unwrap();
    for file in REQUIRED_LAUNCH_FILES
        .iter()
        .map(|file| Path::new(LAUNCH_FILES_DIR).join(file))
        .chain([PathBuf::from(SUBSTITUTE)])
    {
        let path = s.data.join(file);
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        refused(|error| matches!(error, LaunchError::MissingFile { .. }));
        fs::write(&path, b"another build").unwrap();
        refused(|error| matches!(error, LaunchError::WrongBuild { .. }));
        fs::write(&path, bytes).unwrap();
    }
    let stray = s.data.join(LAUNCH_FILES_DIR).join(STRAY_PATCHES);
    fs::create_dir_all(&stray).unwrap();
    refused(|error| matches!(error, LaunchError::StrayPatches));
    fs::remove_dir(&stray).unwrap();
    plan().unwrap();
}

#[test]
fn a_stand_in_that_checks_files_names_a_bad_client_before_reading_the_recipes() {
    let s = setup("stand-in-files-order");
    let bad_hashes = || {
        Err(LaunchError::BadHashOverride {
            reason: "the path must be absolute".to_owned(),
        })
    };
    let missing = s.data.join("no-such-client");
    let error = plan_stand_in(&s.data, ID, missing, bad_hashes).unwrap_err();
    assert!(
        matches!(error, LaunchError::GameClientNotExecutable),
        "{error:?}"
    );
    let script = recording_stand_in(&s.data, &s.data.join("record"));
    let error = plan_stand_in(&s.data, ID, script, bad_hashes).unwrap_err();
    assert!(
        matches!(error, LaunchError::GameClientIsScript),
        "{error:?}"
    );
    let error = plan_stand_in(&s.data, ID, PathBuf::from(COMPILED), bad_hashes).unwrap_err();
    assert!(
        matches!(error, LaunchError::BadHashOverride { .. }),
        "{error:?}"
    );
}

#[test]
fn a_stand_in_that_checks_files_needs_neither_the_engine_nor_a_recipe() {
    let s = setup("stand-in-files-only");
    let client = PathBuf::from(COMPILED);
    let plan = || plan_stand_in(&s.data, ID, client.clone(), || Ok(s.recipes.clone()));
    fs::remove_dir_all(&s.engine).unwrap();
    assert_eq!(plan().unwrap().executable(), client);
    assert!(matches!(s.plan(), Err(LaunchError::EngineNotBuilt { .. })));
    fs::remove_dir_all(s.data.join(LAUNCH_FILES_DIR)).unwrap();
    assert!(matches!(plan(), Err(LaunchError::MissingFile { .. })));
    install(&s.data, "1.21.72.01", &[]);
    write_profiles(&s.data, Some("1.21.72.01"));
    plan().unwrap();
}

#[test]
fn a_stand_in_still_needs_an_installed_version_and_no_running_game() {
    let s = setup("stand-in-refused");
    let client = PathBuf::from(COMPILED);
    let check = || check_for(&s.data, &s.engine, ID, unchecked(client.clone()));
    write_profiles(&s.data, Some("1.26.99.1"));
    assert!(matches!(check(), Err(LaunchError::NotInstalled { .. })));
    write_profiles(&s.data, None);
    assert!(matches!(check(), Err(LaunchError::NoVersion { .. })));
    assert!(matches!(
        check_for(&s.data, &s.engine, "p9", unchecked(client.clone())),
        Err(LaunchError::UnknownProfile { .. })
    ));
    write_profiles(&s.data, Some(VERSION));
    let game = sleeping_game(&s.data);
    assert!(matches!(check(), Err(LaunchError::Playing { .. })));
    game.stop().unwrap();
    check().unwrap();
}

#[test]
fn a_stand_in_that_is_not_an_executable_file_is_refused() {
    let s = setup("stand-in-missing");
    let missing = s.data.join("no-such-client");
    assert!(matches!(
        check_for(&s.data, &s.engine, ID, unchecked(missing)),
        Err(LaunchError::GameClientNotExecutable)
    ));
    let plain = s.data.join("plain");
    fs::write(&plain, b"#!/bin/sh\n").unwrap();
    assert!(matches!(
        check_for(&s.data, &s.engine, ID, unchecked(plain)),
        Err(LaunchError::GameClientNotExecutable)
    ));
    assert!(matches!(
        check_for(&s.data, &s.engine, ID, unchecked(s.data.clone())),
        Err(LaunchError::GameClientNotExecutable)
    ));
}

#[test]
fn a_stand_in_script_is_refused_as_its_argv0_would_not_be_the_bundles() {
    let s = setup("stand-in-script");
    let script = recording_stand_in(&s.data, &s.data.join("record"));
    let error = check_for(&s.data, &s.engine, ID, unchecked(script)).unwrap_err();
    assert!(
        matches!(error, LaunchError::GameClientIsScript),
        "{error:?}"
    );
    assert!(error.to_string().contains("compiled program"), "{error}");
    let empty = s.data.join("empty");
    fs::write(&empty, b"").unwrap();
    fs::set_permissions(&empty, fs::Permissions::from_mode(0o755)).unwrap();
    check_for(&s.data, &s.engine, ID, unchecked(empty)).unwrap();
}

#[test]
fn a_stand_in_is_ready_where_the_clients_socket_path_would_be_too_long() {
    let s = setup("stand-in-socket");
    let deep = s.data.with_file_name("x".repeat(60));
    fs::rename(&s.data, &deep).unwrap();
    assert!(socket_path(&deep).as_os_str().len() > SOCKET_PATH_MAX);
    assert!(matches!(
        s.plan_at(&deep, ID),
        Err(LaunchError::SocketPathTooLong { .. })
    ));
    check_for(&deep, &s.engine, ID, unchecked(COMPILED)).unwrap();
}

#[test]
fn a_stand_in_gets_the_engines_arguments_environment_and_folders() {
    let s = setup("stand-in-same");
    let client = PathBuf::from(COMPILED);
    let engine = s.plan().unwrap();
    let stand_in = plan_for(&s.data, &s.engine, ID, unchecked(client)).unwrap();
    assert_eq!(stand_in.args(), engine.args());
    assert_eq!(stand_in.env(), engine.env());
    assert_eq!(stand_in.env_removed(), engine.env_removed());
    assert_eq!(stand_in.working_dir(), engine.working_dir());
    assert_eq!(stand_in.folders, engine.folders);
    assert_eq!(stand_in.run_folder, engine.run_folder);
}

#[test]
fn a_stand_in_runs_with_the_launchs_arguments_environment_folder_and_log() {
    let s = setup("stand-in-run");
    let record = s.data.join("record");
    fs::remove_dir_all(&s.engine).unwrap();
    let mut launch = check_for(&s.data, &s.engine, ID, unchecked(COMPILED)).unwrap();
    // A script shows what the program was started with; check refuses one only for the running-game record's sake.
    launch.program = Program::StandIn(recording_stand_in(&s.data, &record));
    let claimed = claim(&s.data).unwrap();
    prepare(&launch).unwrap();
    let log = open_log(&launch).unwrap();
    let game = claimed.start(&launch, &log).unwrap();
    assert_eq!(game.wait(&AtomicBool::new(false)).unwrap(), Outcome::Quit);

    let mut expected: Vec<String> = launch
        .args()
        .iter()
        .map(|arg| format!("arg {}", arg.to_string_lossy()))
        .collect();
    for (name, value) in launch.env() {
        expected.push(format!("env {name}={}", value.display()));
    }
    expected.push(format!("cwd {}", launch.working_dir().display()));
    let recorded = fs::read_to_string(&record).unwrap();
    assert_eq!(recorded.lines().collect::<Vec<_>>(), expected);
    assert_eq!(
        fs::read_to_string(log.path()).unwrap(),
        "Loaded Minecraft library\n"
    );
    assert!(launch.run_folder.join(ABI_DIR).join("libfmod.so").exists());
    assert!(running(&s.data).unwrap().is_none());
}

#[test]
fn preparing_a_stand_in_leaves_the_engine_and_the_helper_bundle_alone() {
    let s = setup("stand-in-prepare");
    let client = PathBuf::from(COMPILED);
    let launch = plan_for(&s.data, &s.engine, ID, unchecked(client)).unwrap();
    prepare(&launch).unwrap();
    assert!(fs::symlink_metadata(s.engine.join(ANGLE_LINK)).is_err());
    assert!(fs::symlink_metadata(gamebundle::bundle_dir(&s.data)).is_err());
    for folder in &launch.folders {
        assert!(folder.is_dir(), "{}", folder.display());
    }
}

/// The record's check compares `ps -o comm`, the process's argv[0], with the helper bundle's executable. A stand-in
/// is started directly, with that path as its argv[0], so it passes the check without the bundle existing.
/// `/bin/sleep` is a stand-in that is not a script, whose argv[0] the kernel would replace with its interpreter's.
#[test]
fn a_running_stand_in_is_recorded_as_the_running_game() {
    let s = setup("stand-in-record");
    let mut launch = plan_for(&s.data, &s.engine, ID, unchecked("/bin/sleep")).unwrap();
    launch.args = vec![OsString::from("30")];
    let claimed = claim(&s.data).unwrap();
    prepare(&launch).unwrap();
    let log = open_log(&launch).unwrap();
    let game = claimed.start(&launch, &log).unwrap();
    assert!(fs::symlink_metadata(gamebundle::bundle_dir(&s.data)).is_err());
    let recorded = running(&s.data).unwrap();
    let stopped = game.stop();
    let recorded = recorded.expect("the stand-in's record is not live");
    assert_eq!(recorded.pid(), game.pid());
    assert_eq!(recorded.profile(), ID);
    assert_eq!(stopped.unwrap(), Outcome::Stopped);
    assert!(running(&s.data).unwrap().is_none());
}

/// Runs this test binary again with `$BMAC_GAME_CLIENT` set to `value`, the variables in `env` set and `child` set to
/// `1`, as `std::env::set_var` is unsafe and the workspace forbids unsafe code. The child runs only `test`, whose
/// `child` branch reads the overrides from its environment.
fn stand_in_in_a_child(test: &str, child: &str, value: &str, env: &[(&str, &str)]) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(child, "1")
        .env(GAME_CLIENT_ENV, value)
        .env_remove(STAND_IN_CHECKS_FILES_ENV)
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(
        stdout.contains("1 passed"),
        "the child ran no test: {stdout}"
    );
}

#[cfg(debug_assertions)]
#[test]
fn a_debug_build_reads_the_stand_in_from_the_environment() {
    const CHILD: &str = "BMAC_STAND_IN_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(stand_in().unwrap(), unchecked("/opt/fake_game"));
        return;
    }
    stand_in_in_a_child(
        "launch::tests::a_debug_build_reads_the_stand_in_from_the_environment",
        CHILD,
        "/opt/fake_game",
        &[],
    );
}

#[cfg(debug_assertions)]
#[test]
fn check_reports_a_running_game_before_reading_the_stand_in_variable() {
    const CHILD: &str = "BMAC_STAND_IN_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let s = setup("stand-in-playing-first");
        let game = sleeping_game(&s.data);
        let error = check(&s.data, &s.engine, ID).unwrap_err();
        assert!(matches!(error, LaunchError::Playing { .. }), "{error:?}");
        game.stop().unwrap();
        let error = check(&s.data, &s.engine, ID).unwrap_err();
        assert!(
            matches!(error, LaunchError::RelativeGameClient),
            "{error:?}"
        );
        return;
    }
    stand_in_in_a_child(
        "launch::tests::check_reports_a_running_game_before_reading_the_stand_in_variable",
        CHILD,
        "fake_game",
        &[],
    );
}

#[cfg(not(debug_assertions))]
#[test]
fn a_release_build_ignores_the_stand_in_variable() {
    const CHILD: &str = "BMAC_STAND_IN_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(stand_in().unwrap(), None);
        let s = setup("stand-in-release");
        assert!(matches!(
            check(&s.data, &s.engine, ID),
            Err(LaunchError::WrongBuild { .. })
        ));
        return;
    }
    stand_in_in_a_child(
        "launch::tests::a_release_build_ignores_the_stand_in_variable",
        CHILD,
        "/bin/sleep",
        &[],
    );
}

#[cfg(debug_assertions)]
#[test]
fn a_debug_builds_check_reads_the_file_check_variable_from_the_environment() {
    const CHILD: &str = "BMAC_STAND_IN_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let s = setup("stand-in-files-env");
        fs::remove_dir_all(&s.engine).unwrap();
        // The fixture files are not the builds the built-in recipe expects.
        let error = check(&s.data, &s.engine, ID).unwrap_err();
        assert!(matches!(error, LaunchError::WrongBuild { .. }), "{error:?}");
        return;
    }
    stand_in_in_a_child(
        "launch::tests::a_debug_builds_check_reads_the_file_check_variable_from_the_environment",
        CHILD,
        COMPILED,
        &[(STAND_IN_CHECKS_FILES_ENV, "1")],
    );
}

/// `$BMAC_LAUNCH_HASHES` is relative, which the recipes refuse, and `$BMAC_GAME_CLIENT` names no file: the check
/// names the client.
#[cfg(debug_assertions)]
#[test]
fn a_debug_builds_check_names_a_bad_stand_in_before_a_bad_hash_override() {
    const CHILD: &str = "BMAC_STAND_IN_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let s = setup("stand-in-files-env-order");
        let error = check(&s.data, &s.engine, ID).unwrap_err();
        assert!(
            matches!(error, LaunchError::GameClientNotExecutable),
            "{error:?}"
        );
        return;
    }
    stand_in_in_a_child(
        "launch::tests::a_debug_builds_check_names_a_bad_stand_in_before_a_bad_hash_override",
        CHILD,
        "/no/such/client",
        &[
            (STAND_IN_CHECKS_FILES_ENV, "1"),
            (LAUNCH_HASHES_ENV, "hashes.txt"),
        ],
    );
}

/// With the engine gone, a stand-in that checks files would refuse the fixtures as another build, and one that
/// checks none would be ready; only the engine's own launch asks for the engine.
#[cfg(not(debug_assertions))]
#[test]
fn a_release_build_ignores_the_file_check_variable() {
    const CHILD: &str = "BMAC_STAND_IN_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(stand_in().unwrap(), None);
        let s = setup("stand-in-files-release");
        fs::remove_dir_all(&s.engine).unwrap();
        let error = check(&s.data, &s.engine, ID).unwrap_err();
        assert!(
            matches!(error, LaunchError::EngineNotBuilt { .. }),
            "{error:?}"
        );
        return;
    }
    stand_in_in_a_child(
        "launch::tests::a_release_build_ignores_the_file_check_variable",
        CHILD,
        COMPILED,
        &[(STAND_IN_CHECKS_FILES_ENV, "1")],
    );
}

/// [`Steps`] that record each call by name, and fail at the step `fail_at` names.
#[derive(Default)]
struct RecordedSteps {
    calls: Vec<String>,
    fail_at: Option<&'static str>,
    waiting: Option<std::sync::mpsc::Sender<()>>,
}

#[derive(Debug)]
enum StepError {
    Launch(LaunchError),
    Failed(&'static str),
}

impl From<LaunchError> for StepError {
    fn from(error: LaunchError) -> Self {
        Self::Launch(error)
    }
}

impl RecordedSteps {
    fn call(&mut self, step: &'static str) -> Result<(), StepError> {
        self.calls.push(step.to_owned());
        match self.fail_at {
            Some(failing) if failing == step => Err(StepError::Failed(step)),
            _ => Ok(()),
        }
    }
}

impl Steps for RecordedSteps {
    type Error = StepError;

    fn checked(&mut self) -> Result<(), StepError> {
        self.call("checked")
    }

    fn waiting(&mut self) {
        self.calls.push("waiting".to_owned());
        if let Some(waiting) = &self.waiting {
            waiting.send(()).unwrap();
        }
    }

    fn prepared(&mut self) -> Result<(), StepError> {
        self.call("prepared")
    }

    fn log_opened(&mut self, log: &GameLog) {
        self.calls.push(format!("log {}", log.path().display()));
    }
}

/// [`plan_for`] with a stand-in, `program`, which gets `args` in place of the launch's arguments.
fn stand_in_plan(
    s: &Setup,
    program: PathBuf,
    args: &[&str],
) -> impl Fn() -> Result<Launch, LaunchError> + Send + use<> {
    let (data, engine, args) = (s.data.clone(), s.engine.clone(), os(args));
    move || {
        let mut launch = plan_for(&data, &engine, ID, unchecked(COMPILED))?;
        launch.program = Program::StandIn(program.clone());
        launch.args.clone_from(&args);
        Ok(launch)
    }
}

fn the_one_log(data: &Path) -> PathBuf {
    let logs: Vec<PathBuf> = fs::read_dir(paths::logs_dir(data).join(ID))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(logs.len(), 1, "{logs:?}");
    logs.into_iter().next().unwrap()
}

#[test]
fn begin_runs_the_steps_in_order_and_starts_the_game_as_the_running_one() {
    let s = setup("begin-order");
    let mut steps = RecordedSteps::default();
    let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
    let started = begin_with(&s.data, plan, &mut steps).unwrap();
    let recorded = running(&s.data).unwrap();
    let stopped = started.playing.stop();

    let log = the_one_log(&s.data);
    assert_eq!(
        steps.calls,
        ["checked", "prepared", &format!("log {}", log.display())]
    );
    let recorded = recorded.expect("the started game is not the running one");
    assert_eq!(recorded.pid(), started.playing.pid());
    assert_eq!(recorded.profile(), ID);
    assert_eq!(recorded.log(), log);
    assert_eq!(stopped.unwrap(), Outcome::Stopped);
    assert!(running(&s.data).unwrap().is_none());
}

#[test]
fn begin_hands_back_a_reader_of_the_games_log_from_its_first_line() {
    let s = setup("begin-reader");
    let stand_in = recording_stand_in(&s.data, &s.data.join("record"));
    let plan = stand_in_plan(&s, stand_in, &[]);
    let started = begin_with(&s.data, plan, &mut NoSteps).unwrap();
    let mut lines = Vec::new();
    let outcome = started
        .playing
        .wait_following(&AtomicBool::new(false), started.log, |line| {
            lines.push(line.to_owned())
        })
        .unwrap();
    assert_eq!(outcome, Outcome::Quit);
    assert_eq!(lines, ["Loaded Minecraft library"]);
}

#[test]
fn begin_refuses_with_the_checks_reason_before_any_step_while_a_game_runs() {
    let s = setup("begin-playing");
    let game = sleeping_game(&s.data);
    let mut steps = RecordedSteps::default();
    let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
    let refused = begin_with(&s.data, plan, &mut steps);
    game.stop().unwrap();
    match refused {
        Err(StepError::Launch(LaunchError::Playing { profile })) => assert_eq!(profile, "p1"),
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("a second game started"),
    }
    assert!(steps.calls.is_empty(), "{:?}", steps.calls);
}

#[test]
fn a_failed_step_ends_begin_there_and_releases_the_claim() {
    for (failing, calls) in [
        ("checked", &["checked"][..]),
        ("prepared", &["checked", "prepared"][..]),
    ] {
        let s = setup(&format!("begin-fails-{failing}"));
        let mut steps = RecordedSteps {
            fail_at: Some(failing),
            ..RecordedSteps::default()
        };
        let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
        let launch = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"])().unwrap();
        match begin_with(&s.data, plan, &mut steps) {
            Err(StepError::Failed(step)) => assert_eq!(step, failing),
            Err(other) => panic!("{other:?}"),
            Ok(_) => panic!("a game started after {failing} failed"),
        }
        assert_eq!(steps.calls, calls);
        assert_eq!(
            launch.run_folder.exists(),
            failing == "prepared",
            "{failing}"
        );
        assert!(!paths::logs_dir(&s.data).exists(), "{failing}");
        assert!(running(&s.data).unwrap().is_none());
        claim_at_once(&s.data);
    }
}

/// Takes the claim, panicking instead of waiting when something still holds it, so a leaked claim fails a test
/// rather than hanging it.
///
/// Another test thread's fork holds a copy of the lock's descriptor until its exec closes it, so a free claim can
/// read as held for that moment. Each try unwinds out of `claim_waiting` before it blocks, which closes its
/// descriptor, and the tries stop after about a second.
fn claim_at_once(data: &Path) -> Claim {
    struct Held;
    for _ in 0..50 {
        let tried = std::panic::catch_unwind(|| {
            claim_waiting(data, || std::panic::panic_any(Held)).unwrap()
        });
        match tried {
            Ok(claim) => return claim,
            Err(payload) if payload.is::<Held>() => std::thread::sleep(Duration::from_millis(20)),
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }
    panic!("the claim is still held")
}

#[test]
fn a_game_that_fails_to_start_ends_begin_after_the_log_and_releases_the_claim() {
    let s = setup("begin-start-fails");
    let mut steps = RecordedSteps::default();
    let plan = stand_in_plan(&s, s.data.join("no-such-stand-in"), &[]);
    match begin_with(&s.data, plan, &mut steps) {
        Err(StepError::Launch(LaunchError::Start(_))) => {}
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("a missing stand-in started"),
    }
    let log = the_one_log(&s.data);
    assert_eq!(
        steps.calls,
        ["checked", "prepared", &format!("log {}", log.display())]
    );
    assert!(running(&s.data).unwrap().is_none());
    claim_at_once(&s.data);
}

#[test]
fn begin_says_once_that_it_waits_for_another_claim_then_starts_after_it() {
    let s = setup("begin-waiting");
    let held = claim(&s.data).unwrap();
    let (sender, waited) = std::sync::mpsc::channel();
    let mut steps = RecordedSteps {
        waiting: Some(sender),
        ..RecordedSteps::default()
    };
    let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
    let data = s.data.clone();
    let begun = std::thread::spawn(move || {
        let started = begin_with(&data, plan, &mut steps);
        (started, steps.calls)
    });
    waited.recv_timeout(Duration::from_secs(10)).unwrap();
    drop(held);
    let (started, calls) = begun.join().unwrap();
    let started = started.unwrap();
    assert_eq!(started.playing.stop().unwrap(), Outcome::Stopped);
    assert_eq!(calls[..3], ["checked", "waiting", "prepared"]);
    assert_eq!(calls.len(), 4);
}

#[test]
fn claiming_at_once_fails_instead_of_waiting_while_the_claim_is_held() {
    let s = setup("claim-at-once");
    let held = claim(&s.data).unwrap();
    let started = std::time::Instant::now();
    let taken = std::panic::catch_unwind(|| claim_at_once(&s.data));
    let why = taken.err().expect("a held claim was taken again");
    assert_eq!(why.downcast_ref::<&str>(), Some(&"the claim is still held"));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    drop(held);
    claim_at_once(&s.data);
}

#[test]
fn claiming_at_once_takes_a_claim_released_a_moment_later() {
    let s = setup("claim-at-once-later");
    let held = claim(&s.data).unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(held);
    });
    claim_at_once(&s.data);
    release.join().unwrap();
}

/// [`Steps`] that run `at_checked` once, between the check and the claim, and record their calls.
struct AtChecked<F> {
    at_checked: Option<F>,
    calls: Vec<&'static str>,
}

impl<F: FnOnce()> Steps for AtChecked<F> {
    type Error = LaunchError;

    fn checked(&mut self) -> Result<(), LaunchError> {
        self.calls.push("checked");
        if let Some(at_checked) = self.at_checked.take() {
            at_checked();
        }
        Ok(())
    }

    fn waiting(&mut self) {
        self.calls.push("waiting");
    }

    fn prepared(&mut self) -> Result<(), LaunchError> {
        self.calls.push("prepared");
        Ok(())
    }

    fn log_opened(&mut self, _log: &GameLog) {
        self.calls.push("log");
    }
}

/// Runs a launch of [`ID`] in a thread while something else holds the claim, runs `meanwhile` once the launch waits,
/// and returns how the launch ended and its steps. `meanwhile` must let go of the claim.
fn launch_that_waits(
    s: &Setup,
    plan: impl Fn() -> Result<Launch, LaunchError> + Send + 'static,
    meanwhile: impl FnOnce(),
) -> (Result<Started, StepError>, Vec<String>) {
    let (sender, waits) = std::sync::mpsc::channel();
    let mut steps = RecordedSteps {
        waiting: Some(sender),
        ..RecordedSteps::default()
    };
    let data = s.data.clone();
    let launching = std::thread::spawn(move || {
        let started = begin_with(&data, plan, &mut steps);
        (started, steps.calls)
    });
    waits
        .recv_timeout(Duration::from_secs(10))
        .expect("the launch did not wait");
    meanwhile();
    launching.join().unwrap()
}

/// Runs `change`, which takes the claim and then the lock on the profiles, in a thread, and returns once it holds the
/// claim. It goes on when the returned lock on the profiles is dropped.
fn stopped_with_the_claim(
    data: &Path,
    change: impl FnOnce(&Path) + Send + 'static,
) -> (fs::File, std::thread::JoinHandle<()>) {
    drop(claim(data).unwrap());
    let profiles = fs::File::open(data).unwrap();
    profiles.lock().unwrap();
    let folder = data.to_path_buf();
    let changing = std::thread::spawn(move || change(&folder));
    let claimed = || {
        let lock = fs::File::open(data.join(".game-running.lock")).unwrap();
        matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock))
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    // Twice, as another test thread's fork can hold a lock this look took for a moment.
    while !(claimed() && claimed()) {
        assert!(
            std::time::Instant::now() < deadline,
            "nothing took the claim"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    (profiles, changing)
}

/// Checks that `ended` is the refusal of an unknown profile, and that the launch made nothing for [`ID`].
fn assert_unknown_and_nothing_made<E: fmt::Debug + Into<StepError>>(
    data: &Path,
    ended: Result<Started, E>,
) {
    match ended.map_err(Into::into) {
        Err(StepError::Launch(LaunchError::UnknownProfile { id })) => assert_eq!(id, ID),
        Err(other) => panic!("{other:?}"),
        Ok(started) => {
            started.playing.stop().unwrap();
            panic!("the deleted profile's game started");
        }
    }
    for folder in paths::PROFILE_FOLDERS {
        assert!(!data.join(folder).join(ID).exists(), "{folder}");
    }
    assert!(!data.join(RUN_DIR).exists());
    assert!(running(data).unwrap().is_none());
    claim_at_once(data);
}

#[test]
fn a_launch_that_waited_for_a_delete_with_data_of_its_profile_starts_nothing() {
    let s = setup("waited-delete-data");
    let world = paths::profile_data_dir(&s.data, ID).join("games/world");
    fs::create_dir_all(&world).unwrap();
    let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
    let (profiles, deleting) = stopped_with_the_claim(&s.data, |data| {
        profiles::delete_with_data(data, ID).unwrap();
    });
    let (ended, calls) = launch_that_waits(&s, plan, || drop(profiles));
    deleting.join().unwrap();
    assert_unknown_and_nothing_made(&s.data, ended);
    assert_eq!(calls, ["checked", "waiting"]);
}

#[test]
fn a_launch_that_waited_while_its_profile_was_deleted_without_its_data_starts_nothing() {
    let s = setup("waited-delete");
    let held = claim(&s.data).unwrap();
    let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
    let (ended, calls) = launch_that_waits(&s, plan, || {
        profiles::delete(&s.data, ID).unwrap();
        drop(held);
    });
    assert_unknown_and_nothing_made(&s.data, ended);
    assert_eq!(calls, ["checked", "waiting"]);
}

/// The delete is over before the launch asks for the claim, so the launch never waits.
#[test]
fn a_delete_between_the_check_and_the_claim_starts_nothing() {
    type Delete = fn(&Path);
    let deletes: [Delete; 2] = [
        |data| profiles::delete_with_data(data, ID).unwrap(),
        |data| profiles::delete(data, ID).unwrap(),
    ];
    for (n, delete) in deletes.into_iter().enumerate() {
        let s = setup(&format!("gap-delete-{n}"));
        let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
        let mut steps = AtChecked {
            at_checked: Some(|| delete(&s.data)),
            calls: Vec::new(),
        };
        let ended = begin_with(&s.data, plan, &mut steps);
        assert_unknown_and_nothing_made(&s.data, ended);
        assert!(!steps.calls.contains(&"prepared"), "{:?}", steps.calls);
    }
}

#[test]
fn a_version_deleted_between_the_check_and_the_claim_starts_nothing() {
    let s = setup("gap-version");
    let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
    let mut steps = AtChecked {
        at_checked: Some(|| installed::delete(&s.data, VERSION).unwrap()),
        calls: Vec::new(),
    };
    match begin_with(&s.data, plan, &mut steps) {
        Err(LaunchError::NotInstalled { version }) => assert_eq!(version, VERSION),
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("a game started on a deleted version"),
    }
    assert!(!s.data.join(RUN_DIR).exists());
    assert!(!paths::profile_data_dir(&s.data, ID).exists());
}

/// Gives [`ID`] another name, version and window size, all three with calls that do not take the claim.
fn change_the_profile(data: &Path) {
    profiles::rename(data, ID, "Renamed").unwrap();
    profiles::set_version(data, ID, "1.26.0.2").unwrap();
    let size = profiles::WindowSize::new(1600, 900).unwrap();
    profiles::set_window(data, ID, Some(size)).unwrap();
}

/// A launch's plan with a stand-in that writes down what it was started with, and the file it writes to.
fn recorded_plan(
    s: &Setup,
) -> (
    impl Fn() -> Result<Launch, LaunchError> + Send + use<>,
    PathBuf,
) {
    let record = s.data.join("record");
    let stand_in = recording_stand_in(&s.data, &record);
    let (data, engine) = (s.data.clone(), s.engine.clone());
    let plan = move || {
        let mut launch = plan_for(&data, &engine, ID, unchecked(COMPILED))?;
        launch.program = Program::StandIn(stand_in.clone());
        Ok(launch)
    };
    (plan, record)
}

/// Checks that the game started with what [`change_the_profile`] set and with nothing of the profile before it.
fn assert_started_as_changed(s: &Setup, started: Started, record: &Path) {
    let ended = started.playing.wait(&AtomicBool::new(false)).unwrap();
    assert_eq!(ended, Outcome::Quit);
    let recorded = fs::read_to_string(record).unwrap();
    let run = s.data.join(RUN_DIR);
    let expected = [
        format!("arg -dg\narg {}\n", run.join("1.26.0.2").display()),
        "arg -wt\narg Renamed\n".to_owned(),
        "arg -ww\narg 1600\narg -wh\narg 900\n".to_owned(),
    ];
    for text in expected {
        assert!(recorded.contains(&text), "{text:?} is not in {recorded}");
    }
    assert!(run.join("1.26.0.2").join(ABI_DIR).is_dir());
    assert!(!run.join(VERSION).exists());
}

#[test]
fn a_launch_that_waited_starts_the_profile_as_it_is_after_the_wait() {
    let s = setup("waited-changed");
    install(&s.data, "1.26.0.2", &[]);
    let (plan, record) = recorded_plan(&s);
    let held = claim(&s.data).unwrap();
    let (started, calls) = launch_that_waits(&s, plan, || {
        change_the_profile(&s.data);
        drop(held);
    });
    assert_started_as_changed(&s, started.unwrap(), &record);
    assert_eq!(calls[..3], ["checked", "waiting", "prepared"]);
    assert_eq!(calls.len(), 4);
}

#[test]
fn a_profile_changed_between_the_check_and_the_claim_starts_as_changed() {
    let s = setup("gap-changed");
    install(&s.data, "1.26.0.2", &[]);
    let (plan, record) = recorded_plan(&s);
    let mut steps = AtChecked {
        at_checked: Some(|| change_the_profile(&s.data)),
        calls: Vec::new(),
    };
    let started = begin_with(&s.data, plan, &mut steps).unwrap();
    assert_started_as_changed(&s, started, &record);
}

#[test]
fn a_launch_that_waited_for_a_duplicate_starts_its_own_profile() {
    let s = setup("waited-duplicate");
    let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
    let (profiles, duplicating) = stopped_with_the_claim(&s.data, |data| {
        assert_eq!(profiles::duplicate(data, ID).unwrap().id(), "p3");
    });
    let (started, calls) = launch_that_waits(&s, plan, || drop(profiles));
    duplicating.join().unwrap();
    let recorded = running(&s.data).unwrap();
    assert_eq!(started.unwrap().playing.stop().unwrap(), Outcome::Stopped);
    assert_eq!(recorded.expect("no game is recorded").profile(), ID);
    assert_eq!(calls[..3], ["checked", "waiting", "prepared"]);
    assert!(!paths::profile_data_dir(&s.data, "p3").exists());
}

#[test]
fn a_launch_that_waited_checks_the_launch_files_again() {
    let s = setup("waited-files");
    let held = claim(&s.data).unwrap();
    let (data, engine) = (s.data.clone(), s.engine.clone());
    let recipes = s.recipes.clone();
    let plan = move || plan_with(&data, &engine, ID, &recipes);
    let (ended, calls) = launch_that_waits(&s, plan, || {
        fs::write(s.data.join(PLAYFAB), "another build").unwrap();
        drop(held);
    });
    match ended {
        Err(StepError::Launch(LaunchError::WrongBuild { role, .. })) => {
            assert_eq!(role, Role::PlayFab)
        }
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("a game started with a launch file of another build"),
    }
    assert_eq!(calls, ["checked", "waiting"]);
    assert!(!paths::profile_data_dir(&s.data, ID).exists());
}

/// The launch files take a while to check, so a launch that nothing overlaps checks them once.
#[test]
fn a_launch_that_does_not_wait_is_planned_once() {
    let s = setup("planned-once");
    let plans = std::cell::Cell::new(0);
    let plan = stand_in_plan(&s, PathBuf::from(COMPILED), &["30"]);
    let counted = || {
        plans.set(plans.get() + 1);
        plan()
    };
    let mut steps = AtChecked {
        at_checked: Some(|| {}),
        calls: Vec::new(),
    };
    let started = begin_with(&s.data, counted, &mut steps).unwrap();
    assert_eq!(started.playing.stop().unwrap(), Outcome::Stopped);
    assert_eq!(steps.calls, ["checked", "prepared", "log"]);
    assert_eq!(plans.get(), 1);
}
