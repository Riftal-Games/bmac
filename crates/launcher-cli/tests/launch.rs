//! Runs `bmac launch ...` with `BMAC_DATA_DIR` and `BMAC_CORE_CACHE` pointing at temp folders, `BMAC_LAUNCH_HASHES`
//! at the hashes of the fixture launch files, and a stand-in client that prints what it was started with.
//!
//! Debug builds only: a release binary ignores these overrides and would read the real folders.
#![cfg(debug_assertions)]

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::launch::{self, BUILT_MARKER, CLIENT, LAUNCH_FILES_DIR, REQUIRED_LAUNCH_FILES};
use launcher_core::paths;
use launcher_core::profiles::PROFILES_FILE;

struct Setup {
    data: PathBuf,
    cache: PathBuf,
    hashes: PathBuf,
    /// `$BMAC_GAME_CLIENT` for every bmac the test runs.
    stand_in: Option<PathBuf>,
    _scratch: Scratch,
}

impl Setup {
    fn engine(&self) -> PathBuf {
        self.cache.join(launch::core_commit())
    }
}

/// Removes a test's scratch folder when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Not `temp_dir()`: its path on macOS is long enough to push the client's socket past the 103-byte limit.
fn scratch(test: &str) -> Scratch {
    let dir = Path::new("/tmp").join(format!("bmac-cli-launch-{}-{test}", std::process::id()));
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

fn install(data: &Path, name: &str) {
    let folder = paths::versions_dir(data).join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(library.with_file_name("libmaesdk.so"), b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
}

const PLAYFAB: &str = "launch-files/mods/patches/libPlayFabMultiplayer.so";
/// Where 1.26.71.1's recipe takes 1.26.0.2's `libmaesdk.so` from, under the data folder.
const SUBSTITUTE: &str = "launch-files/substitutes/1.26.0.2/libmaesdk.so";

/// The files 1.26.71.1's recipe checks by hash, under the data folder: all of them.
const HASHED: [&str; 7] = [
    "launch-files/mvk-angle/libEGL.dylib",
    "launch-files/mvk-angle/libGLESv2.dylib",
    "launch-files/mvk-angle/libMoltenVK.dylib",
    "launch-files/mvk-angle/MoltenVK_icd.json",
    "launch-files/mods/libmcpelauncher-updates.so",
    PLAYFAB,
    SUBSTITUTE,
];

/// Writes `shasum -a 256` of each [`HASHED`] fixture file to `hashes`, as the manual's check lists them.
fn write_hashes(data: &Path, hashes: &Path) {
    let output = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .args(HASHED)
        .current_dir(data)
        .output()
        .expect("run shasum");
    assert!(output.status.success(), "{output:?}");
    fs::write(hashes, output.stdout).unwrap();
}

fn script(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A data folder ready to launch `p2`, "Survival", on 1.26.71.1, and an engine build whose client prints each
/// argument, `XDG_DATA_HOME` and its working directory, then exits 3. The client is a `/bin/sh` script, and macOS
/// drops `DYLD_*` variables when it starts a protected binary such as `/bin/sh`, so their removal is tested in
/// launcher-core instead.
fn setup(test: &str) -> Setup {
    setup_with(
        test,
        "for a in \"$@\"; do echo \"arg $a\"; done\n\
         echo \"XDG_DATA_HOME=$XDG_DATA_HOME\"\n\
         echo \"cwd $(pwd -P)\"\n\
         exit 3\n",
    )
}

/// [`setup`] with a client that runs `body`.
fn setup_with(test: &str, body: &str) -> Setup {
    let scratch = scratch(test);
    let root = scratch.0.clone();
    let data = root.join("data");
    install(&data, "1.26.71.1");
    fs::write(
        data.join(PROFILES_FILE),
        "{\"schema\":1,\"next_id\":3,\"profiles\":[\
         {\"id\":\"p1\",\"name\":\"Default\",\"version\":null},\
         {\"id\":\"p2\",\"name\":\"Survival\",\"version\":\"1.26.71.1\"}]}",
    )
    .unwrap();
    for file in REQUIRED_LAUNCH_FILES {
        let path = data.join(LAUNCH_FILES_DIR).join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, file.as_bytes()).unwrap();
    }
    let substitute = data.join(SUBSTITUTE);
    fs::create_dir_all(substitute.parent().unwrap()).unwrap();
    fs::write(substitute, b"libmaesdk.so from 1.26.0.2").unwrap();
    let hashes = root.join("hashes.txt");
    write_hashes(&data, &hashes);
    let setup = Setup {
        data,
        cache: root.join("core"),
        hashes,
        stand_in: None,
        _scratch: scratch,
    };
    let client = setup.engine().join(CLIENT);
    script(&client, body);
    script(
        &client.with_file_name(launcher_core::gamebundle::SIGN_IN_HELPER),
        "",
    );
    fs::write(setup.engine().join(BUILT_MARKER), b"").unwrap();
    setup
}

/// `bmac args` on the setup's data folder, engine and fixture hashes.
fn bmac_command(setup: &Setup, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bmac"));
    command
        .args(args)
        .env(paths::DATA_DIR_ENV, &setup.data)
        .env(launch::CORE_CACHE_ENV, &setup.cache)
        .env(launch::LAUNCH_HASHES_ENV, &setup.hashes);
    if let Some(client) = &setup.stand_in {
        command.env(launch::GAME_CLIENT_ENV, client);
    }
    command
}

fn bmac(setup: &Setup, args: &[&str]) -> Output {
    bmac_command(setup, args).output().expect("run bmac")
}

fn listing(dir: &Path) -> Vec<PathBuf> {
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
}

#[test]
fn dry_run_prints_the_executable_arguments_and_environment_and_writes_nothing() {
    let s = setup("dry-run");
    let root = s.data.parent().unwrap().to_path_buf();
    let before = listing(&root);
    let output = bmac(&s, &["launch", "p2", "--dry-run"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(listing(&root), before);
    let d = s.data.display();
    let expected = format!(
        "executable\t{d}/game-app.noindex/bmac.app/Contents/MacOS/bmac\n\
         arg\t-dg\narg\t{d}/game-run/1.26.71.1\n\
         arg\t-dd\narg\t{d}/profile-data/p2\n\
         arg\t-dc\narg\t{d}/game-cache/p2\n\
         arg\t-wt\narg\tSurvival\n\
         arg\t-ww\narg\t1280\narg\t-wh\narg\t720\n\
         arg\t-m\narg\t{d}/launch-files/mods\n\
         env\tXDG_DATA_HOME={d}/game-xdg/data\n\
         env\tXDG_CACHE_HOME={d}/game-xdg/cache\n\
         unset\tDYLD_*\n\
         unset\tANGLE_DEFAULT_PLATFORM\n\
         cwd\t{d}/profile-data/p2\n"
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn dry_run_prints_the_window_size_saved_in_the_profile() {
    let s = setup("dry-run-window");
    let window = |set: &[&str]| {
        let saved = bmac(&s, &[&["profiles", "set-window", "p2"], set].concat());
        assert!(saved.status.success(), "{saved:?}");
        let output = bmac(&s, &["launch", "p2", "--dry-run"]);
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<&str> = stdout.lines().collect();
        let width = lines.iter().position(|line| *line == "arg\t-ww").unwrap();
        lines[width..width + 4].join(" ").replace("arg\t", "")
    };
    assert_eq!(window(&["1600", "900"]), "-ww 1600 -wh 900");
    assert_eq!(window(&["--default"]), "-ww 1280 -wh 720");
}

#[test]
fn dry_run_with_an_input_socket_prints_two_more_arg_lines_and_only_then() {
    let s = setup("dry-run-input-socket");
    let root = s.data.parent().unwrap().to_path_buf();
    let socket = root.join("in.sock").display().to_string();
    let before = listing(&root);
    let dry_run = |extra: &[&str]| {
        let output = bmac(&s, &[&["launch", "p2", "--dry-run"], extra].concat());
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let without = dry_run(&[]);
    let mods = format!("arg\t{}/launch-files/mods\n", s.data.display());
    let expected = without.replace(
        &mods,
        &format!("{mods}arg\t--input-socket\narg\t{socket}\n"),
    );
    assert_ne!(expected, without);
    assert_eq!(dry_run(&["--input-socket", &socket]), expected);
    assert_eq!(dry_run(&[]), without);
    assert_eq!(listing(&root), before);
}

#[test]
fn an_input_socket_path_the_game_could_not_use_is_refused_with_one_line_before_anything_starts() {
    let s = setup_with("input-socket-refused", "touch started\n");
    let root = s.data.parent().unwrap().to_path_buf();
    let taken = root.join("taken").display().to_string();
    fs::write(&taken, b"").unwrap();
    let long = format!("/{}", "s".repeat(103));
    let before = listing(&s.data);
    for (path, reason) in [
        (
            "in.sock",
            "the input socket's path must be an absolute path".to_owned(),
        ),
        (
            &long,
            "the input socket's path is too long: it is 104 bytes, and macOS allows 103".to_owned(),
        ),
        (
            &taken,
            format!(
                "the input socket's path {taken:?} already exists; the game creates the socket itself, so name a \
                 path where nothing is"
            ),
        ),
    ] {
        for dry_run in [&[][..], &["--dry-run"]] {
            let args = [&["launch", "p2", "--input-socket", path], dry_run].concat();
            let output = bmac(&s, &args);
            assert_eq!(output.status.code(), Some(1), "{output:?}");
            assert!(output.stdout.is_empty(), "{output:?}");
            assert_eq!(
                String::from_utf8(output.stderr).unwrap(),
                format!("bmac: {reason}\n")
            );
        }
    }
    assert!(!client_dir(&s).join("started").exists());
    assert!(!record_path(&s).exists());
    // The claim's lock would show a launch that got past its check.
    assert_eq!(listing(&s.data), before);
}

#[test]
fn launch_help_says_what_an_input_socket_lets_other_programs_do() {
    let s = setup("input-socket-help");
    let output = bmac(&s, &["launch", "--help"]);
    assert!(output.status.success(), "{output:?}");
    let help = String::from_utf8(output.stdout).unwrap();
    let words = help.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("--input-socket <PATH>"), "{help}");
    assert!(
        words.contains(
            "Any program run by the same user can then play the game through that socket"
        ),
        "{help}"
    );
}

/// The app starts games with `launch::begin`, which takes no socket.
#[test]
fn the_app_has_no_way_to_name_an_input_socket() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/src");
    let mut read = 0;
    for path in listing(&src).iter().filter(|path| path.is_file()) {
        let text = fs::read_to_string(path).unwrap();
        for name in ["input_socket", "input-socket", "inputSocket"] {
            assert!(!text.contains(name), "{} has {name}", path.display());
        }
        read += 1;
    }
    assert!(read > 0);
}

const PLAYFAB_MISSING: &str =
    "a launch file is missing: PlayFab (libPlayFabMultiplayer.so); run \"bmac launch-files fetch\"";
const PLAYFAB_WRONG: &str = "a launch file is not the expected build: PlayFab (libPlayFabMultiplayer.so); run \"bmac launch-files \
     fetch\"";

#[test]
fn dry_run_refuses_a_missing_launch_file_by_role_and_writes_nothing() {
    let s = setup("missing");
    fs::remove_file(s.data.join(PLAYFAB)).unwrap();
    let root = s.data.parent().unwrap().to_path_buf();
    let before = listing(&root);
    let output = bmac(&s, &["launch", "p2", "--dry-run"]);
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!("bmac: {PLAYFAB_MISSING}\n")
    );
    assert_eq!(listing(&root), before);
}

#[test]
fn check_prints_ready_exits_0_and_starts_nothing() {
    let s = setup_with("check-ready", "touch started\n");
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ready\n");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert!(!client_dir(&s).join("started").exists());
    assert!(!s.data.join("game-run").exists());
    assert!(!s.data.join("logs").exists());
}

#[test]
fn check_prints_the_playfab_reason_and_exits_non_zero_when_it_is_missing_or_another_build() {
    let s = setup("check-playfab");
    let playfab = s.data.join(PLAYFAB);
    let renamed = playfab.with_extension("so.away");
    fs::rename(&playfab, &renamed).unwrap();
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{PLAYFAB_MISSING}\n")
    );

    fs::write(&playfab, b"PlayFab 1.9.0").unwrap();
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{PLAYFAB_WRONG}\n")
    );

    fs::rename(&renamed, &playfab).unwrap();
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "ready\n");
}

const SUBSTITUTE_MISSING: &str = "a launch file is missing: libmaesdk from 1.26.0.2 (libmaesdk.so); run \"bmac launch-files \
     fetch\"";

#[test]
fn check_and_dry_run_take_libmaesdk_from_launch_files_never_from_an_installed_1_26_0_2() {
    let s = setup("substitute");
    assert!(!paths::versions_dir(&s.data).join("1.26.0.2").exists());
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ready\n");
    let output = bmac(&s, &["launch", "p2", "--dry-run"]);
    assert!(output.status.success(), "{output:?}");

    fs::remove_file(s.data.join(SUBSTITUTE)).unwrap();
    install(&s.data, "1.26.0.2");
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{SUBSTITUTE_MISSING}\n")
    );
    let output = bmac(&s, &["launch", "p2", "--dry-run"]);
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!("bmac: {SUBSTITUTE_MISSING}\n")
    );
}

#[test]
fn check_without_the_fixture_hashes_holds_the_fixtures_to_the_real_builds() {
    let s = setup("check-built-in");
    let output = bmac_command(&s, &["launch", "p2", "--check"])
        .env_remove(launch::LAUNCH_HASHES_ENV)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "a launch file is not the expected build: graphics (libEGL.dylib); run \"bmac launch-files fetch\"\n"
    );
}

const MOD_WRONG: &str = "a launch file is not the expected build: compatibility mod (libmcpelauncher-updates.so); \
     run \"bmac launch-files fetch\"";

#[test]
fn check_names_the_compatibility_mod_when_it_is_not_the_release_build() {
    let s = setup("check-mod");
    let mod_path = s.data.join("launch-files/mods/libmcpelauncher-updates.so");
    // An arm64 ELF header, as S-11's build has: no longer enough.
    let elf = [
        0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 183, 0,
    ];
    fs::write(&mod_path, [&elf[..], b"S-11"].concat()).unwrap();
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{MOD_WRONG}\n")
    );

    // With no fixture line for the mod, the built-in release hash applies to it.
    fs::write(&mod_path, b"mods/libmcpelauncher-updates.so").unwrap();
    assert_eq!(
        String::from_utf8(bmac(&s, &["launch", "p2", "--check"]).stdout).unwrap(),
        "ready\n"
    );
    let hashes = fs::read_to_string(&s.hashes).unwrap();
    let without_mod: String = hashes
        .lines()
        .filter(|line| !line.ends_with("libmcpelauncher-updates.so"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(without_mod.lines().count(), HASHED.len() - 1);
    fs::write(&s.hashes, without_mod).unwrap();
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{MOD_WRONG}\n")
    );
}

#[test]
fn check_names_the_reason_for_each_other_answer() {
    let s = setup("check-reasons");
    fs::remove_file(s.engine().join(BUILT_MARKER)).unwrap();
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("is not built"), "{stdout}");

    let output = bmac(&s, &["launch", "p1", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "the profile \"Default\" has no game version; set one with \"bmac profiles set-version\"\n"
    );
}

#[test]
fn launch_refuses_a_launch_file_of_another_build_before_starting() {
    let s = setup_with("wrong-build", "touch started\n");
    fs::write(s.data.join(PLAYFAB), b"PlayFab 1.9.0").unwrap();
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!("bmac: {PLAYFAB_WRONG}\n")
    );
    assert!(!client_dir(&s).join("started").exists());
    assert!(!s.data.join("game-run").exists());
    assert!(!s.data.join("logs").exists());
}

#[test]
fn launch_refuses_a_missing_substitute_and_names_the_fetch_command() {
    let s = setup_with("missing-substitute", "touch started\n");
    fs::remove_file(s.data.join(SUBSTITUTE)).unwrap();
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr, format!("bmac: {SUBSTITUTE_MISSING}\n"));
    assert!(
        stderr.contains("run \"bmac launch-files fetch\""),
        "{stderr}"
    );
    assert!(!stderr.contains("docs/manual"), "{stderr}");
    assert!(!client_dir(&s).join("started").exists());
    assert!(!s.data.join("game-run").exists());
}

#[test]
fn launch_refuses_an_engine_that_is_not_built() {
    let s = setup("not-built");
    fs::remove_file(s.engine().join(BUILT_MARKER)).unwrap();
    let output = bmac(&s, &["launch", "p2"]);
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("is not built"), "{stderr}");
    assert!(!s.data.join("game-run").exists());
}

#[test]
fn launch_starts_the_client_through_the_bundle_and_returns_its_exit_code() {
    let s = setup("run");
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let d = s.data.display();
    assert!(stdout.contains("arg -wt\narg Survival\n"), "{stdout}");
    assert!(
        stdout.contains(&format!("arg -dg\narg {d}/game-run/1.26.71.1\n")),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!("XDG_DATA_HOME={d}/game-xdg/data\n")),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!("cwd {d}/profile-data/p2\n")),
        "{stdout}"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("bmac: game started, pid "), "{stderr}");
    assert!(
        stderr
            .lines()
            .any(|line| line == "bmac: crashed: the game exited with code 3"),
        "{stderr}"
    );
    assert_eq!(
        fs::read_link(s.engine().join("build/Frameworks/mvk-angle")).unwrap(),
        s.data.join("launch-files/mvk-angle")
    );
    assert_eq!(
        fs::read_link(
            s.data
                .join("game-run/1.26.71.1/lib/arm64-v8a")
                .join("libmaesdk.so")
        )
        .unwrap(),
        s.data.join(SUBSTITUTE)
    );
}

/// A client for the stop tests. It writes its pid to `pid` once its traps are set, appends the name of each
/// signal it gets to `signals`, and on SIGTERM takes 300 ms before writing `done` and exiting 0, so a launcher that
/// returned early would find no `done`. It sleeps in short steps, because `sh` runs a trap only once the command
/// in front of it returns.
const STOPPABLE: &str = "trap 'echo INT >> signals' INT\n\
     trap 'echo TERM >> signals; sleep 0.3; touch done; exit 0' TERM\n\
     echo $$ > pid\n\
     while :; do sleep 0.05; done\n";

/// A running `bmac launch`, its stderr file, and its client's pid. Kills the client when the test ends, so a bmac
/// that exits before its client leaves nothing behind.
struct Running {
    bmac: Child,
    stderr: PathBuf,
    client: u32,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = Command::new("kill")
            .args(["-KILL", &self.client.to_string()])
            .stderr(Stdio::null())
            .status();
    }
}

/// Starts `bmac launch p2` in a process group of its own, as a shell starts a foreground job, and waits until the
/// client has written its pid. Its stderr goes to a file: a client that outlived bmac would hold a pipe open.
fn launch_in_background(setup: &Setup) -> Running {
    let stderr = setup.data.with_file_name("bmac-stderr");
    let bmac = bmac_command(setup, &["launch", "p2"])
        .stdout(Stdio::null())
        .stderr(fs::File::create(&stderr).unwrap())
        .process_group(0)
        .spawn()
        .expect("run bmac");
    let pid_file = client_dir(setup).join("pid");
    let deadline = Instant::now() + Duration::from_secs(10);
    let client_pid = loop {
        if let Some(pid) = fs::read_to_string(&pid_file)
            .ok()
            .and_then(|text| text.trim().parse().ok())
        {
            break pid;
        }
        assert!(Instant::now() < deadline, "the client never started");
        thread::sleep(Duration::from_millis(10));
    };
    Running {
        bmac,
        stderr,
        client: client_pid,
    }
}

/// The client's working directory, where it writes its files.
fn client_dir(setup: &Setup) -> PathBuf {
    setup.data.join("profile-data/p2")
}

fn kill(args: &[&str]) {
    let status = Command::new("kill").args(args).status().unwrap();
    assert!(status.success(), "kill {args:?}");
}

fn running(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// Waits for bmac to exit, killing it after 15 s.
fn finish(running: &mut Running) -> (ExitStatus, String) {
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = running.bmac.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = running.bmac.kill();
            panic!("bmac did not exit");
        }
        thread::sleep(Duration::from_millis(10));
    };
    (status, fs::read_to_string(&running.stderr).unwrap())
}

#[test]
fn sigterm_stops_the_game_and_bmac_exits_0_only_once_the_client_is_gone() {
    let s = setup_with("sigterm", STOPPABLE);
    let mut game = launch_in_background(&s);
    kill(&["-TERM", &game.bmac.id().to_string()]);
    let (status, stderr) = finish(&mut game);
    assert_eq!(status.code(), Some(0), "{stderr}");
    assert!(client_dir(&s).join("done").exists(), "bmac exited first");
    assert!(!running(game.client), "the client is still running");
    assert_eq!(
        fs::read_to_string(client_dir(&s).join("signals")).unwrap(),
        "TERM\n"
    );
    assert!(stderr.contains("bmac: stopping the game\n"), "{stderr}");
}

#[test]
fn ctrl_c_in_the_terminal_reaches_only_bmac_which_stops_the_game() {
    let s = setup_with("sigint", STOPPABLE);
    let mut game = launch_in_background(&s);
    kill(&["-INT", "--", &format!("-{}", game.bmac.id())]);
    let (status, stderr) = finish(&mut game);
    assert_eq!(status.code(), Some(0), "{stderr}");
    assert!(!running(game.client), "the client is still running");
    assert_eq!(
        fs::read_to_string(client_dir(&s).join("signals")).unwrap(),
        "TERM\n"
    );
}

/// bmac's own lines on stderr, after the one that gives the pid.
fn closing_lines(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter(|line| line.starts_with("bmac: ") && !line.starts_with("bmac: game started"))
        .collect()
}

#[test]
fn exit_51_ends_bmac_non_zero_with_one_line_naming_incompatible() {
    let s = setup_with("incompatible", "exit 51\n");
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(51), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        closing_lines(&stderr),
        ["bmac: incompatible: the game library did not load (exit code 51)"]
    );
}

#[test]
fn a_client_ended_by_a_signal_ends_bmac_non_zero_with_one_line_naming_crashed() {
    let s = setup_with("killed", "kill -KILL $$\n");
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        closing_lines(&stderr),
        ["bmac: crashed: the game was ended by signal 9"]
    );
}

#[test]
fn a_client_that_quits_ends_bmac_with_0_and_no_closing_line() {
    let s = setup_with("quit", "exit 0\n");
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(closing_lines(&stderr).is_empty(), "{stderr}");
}

/// The path on the first line of bmac's stdout, which must read `log: <path>`.
fn log_path(stdout: &str) -> PathBuf {
    let first = stdout.lines().next().unwrap_or_default();
    PathBuf::from(
        first
            .strip_prefix("log: ")
            .unwrap_or_else(|| panic!("the first line is not the log's: {stdout}")),
    )
}

#[test]
fn launch_prints_the_log_path_first_then_the_games_lines_which_the_log_holds_too() {
    let s = setup_with(
        "log",
        "echo one\necho two >&2\nprintf 'th\\377ree\\n'\nprintf 'last'\n",
    );
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let path = log_path(&stdout);
    assert_eq!(path.parent(), Some(s.data.join("logs/p2").as_path()));
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(
        name.len() == "20261219T153012Z.log".len() && name.ends_with("Z.log"),
        "{name}"
    );
    let game_lines: Vec<_> = stdout.lines().skip(1).collect();
    assert_eq!(game_lines, ["one", "two", "th\u{FFFD}ree", "last"]);
    let held = fs::read(&path).unwrap();
    assert_eq!(held, b"one\ntwo\nth\xffree\nlast");
}

#[test]
fn a_profile_keeps_its_newest_ten_logs() {
    let s = setup_with("ten", "exit 0\n");
    let dir = s.data.join("logs/p2");
    fs::create_dir_all(&dir).unwrap();
    for day in 10..22 {
        fs::write(dir.join(format!("200001{day}T000000Z.log")), b"old").unwrap();
    }
    let output = bmac(&s, &["launch", "p2"]);
    assert!(output.status.success(), "{output:?}");
    let newest = log_path(&String::from_utf8(output.stdout).unwrap());
    let mut names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    names.sort();
    let mut expected: Vec<_> = (13..22)
        .map(|day| dir.join(format!("200001{day}T000000Z.log")))
        .collect();
    expected.push(newest);
    assert_eq!(names, expected);
}

#[test]
fn launch_refuses_a_logs_folder_it_cannot_write_and_starts_nothing() {
    let s = setup_with("no-log", "touch started\n");
    fs::write(s.data.join("logs"), b"").unwrap();
    let output = bmac(&s, &["launch", "p2"]);
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains(&format!(
            "bmac: could not write {}",
            s.data.join("logs").display()
        )),
        "{stderr}"
    );
    assert!(!client_dir(&s).join("started").exists());
}

/// Kills a client when the test ends, passed or failed.
struct KillOnDrop(u32);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = Command::new("kill")
            .args(["-KILL", &self.0.to_string()])
            .stderr(Stdio::null())
            .status();
    }
}

/// The newest log in the profile's folder.
fn newest_log(setup: &Setup) -> PathBuf {
    let mut logs: Vec<_> = fs::read_dir(setup.data.join("logs/p2"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    logs.sort();
    logs.pop().expect("no log")
}

#[test]
fn a_game_outlives_a_bmac_killed_while_its_output_pipe_is_closed_and_keeps_its_log() {
    let s = setup_with(
        "outlives",
        "echo $$ > pid\ni=0\nwhile [ ! -e release ]; do echo \"tick $i\"; i=$((i+1)); sleep 0.02; done\n\
         echo released\ntouch done\n",
    );
    let mut child = bmac_command(&s, &["launch", "p2"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .expect("run bmac");
    let pid_file = client_dir(&s).join("pid");
    let deadline = Instant::now() + Duration::from_secs(10);
    let client: u32 = loop {
        if let Some(pid) = fs::read_to_string(&pid_file)
            .ok()
            .and_then(|text| text.trim().parse().ok())
        {
            break pid;
        }
        assert!(Instant::now() < deadline, "the client never started");
        thread::sleep(Duration::from_millis(10));
    };
    let _cleanup = KillOnDrop(client);
    drop(child.stdout.take());
    kill(&["-KILL", &child.id().to_string()]);
    child.wait().unwrap();
    let log = newest_log(&s);
    let size = || fs::metadata(&log).unwrap().len();
    let at_kill = size();
    thread::sleep(Duration::from_millis(300));
    assert!(running(client), "the client died with bmac");
    assert!(size() > at_kill, "the client stopped writing its log");
    fs::write(client_dir(&s).join("release"), b"").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client_dir(&s).join("done").exists() {
        assert!(Instant::now() < deadline, "the client did not finish");
        thread::sleep(Duration::from_millis(10));
    }
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.starts_with("tick 0\n"), "{text}");
    assert!(text.ends_with("released\n"), "{text}");
}

#[test]
fn a_reader_that_stops_early_does_not_end_the_game_or_bmac() {
    let s = setup_with(
        "reader-gone",
        "echo first\nwhile [ ! -e release ]; do sleep 0.02; done\n\
         i=0\nwhile [ $i -lt 200 ]; do echo \"after $i\"; i=$((i+1)); done\ntouch done\nexit 0\n",
    );
    let mut child = bmac_command(&s, &["launch", "p2"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("run bmac");
    let mut stdout = child.stdout.take().unwrap();
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while !String::from_utf8_lossy(&seen).contains("first\n") {
        assert_eq!(stdout.read(&mut byte).unwrap(), 1, "bmac's stdout ended");
        seen.push(byte[0]);
    }
    drop(stdout);
    fs::write(client_dir(&s).join("release"), b"").unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("bmac did not exit");
        }
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(status.code(), Some(0));
    assert!(client_dir(&s).join("done").exists());
    let text = fs::read_to_string(newest_log(&s)).unwrap();
    assert!(text.ends_with("after 199\n"), "{text}");
}

/// A stand-in client that is a binary, not a script: a script's process runs `/bin/sh`, and bmac takes a game for
/// running only while its pid runs the helper bundle's executable. It runs `/bin/sh SCRIPT` with its arguments as a
/// child, ignoring SIGTERM and SIGINT itself, and exits as that child did. Its child gets the game's signals, which
/// go to the whole process group.
const WRAPPER: &str = r#"
#include <errno.h>
#include <signal.h>
#include <stdlib.h>
#include <sys/wait.h>
#include <unistd.h>

int main(int argc, char **argv) {
    signal(SIGTERM, SIG_IGN);
    signal(SIGINT, SIG_IGN);
    pid_t child = fork();
    if (child < 0) return 120;
    if (child == 0) {
        signal(SIGTERM, SIG_DFL);
        signal(SIGINT, SIG_DFL);
        char **args = calloc(argc + 2, sizeof *args);
        args[0] = "/bin/sh";
        args[1] = SCRIPT;
        for (int i = 1; i < argc; i++) args[i + 1] = argv[i];
        execv("/bin/sh", args);
        _exit(121);
    }
    int status;
    while (waitpid(child, &status, 0) < 0) {
        if (errno != EINTR) return 123;
    }
    if (WIFSIGNALED(status)) {
        signal(WTERMSIG(status), SIG_DFL);
        raise(WTERMSIG(status));
    }
    return WEXITSTATUS(status);
}
"#;

/// [`setup_with`], its client compiled from [`WRAPPER`] around a script that runs `body`. `cc` is the linker Rust
/// uses on macOS, so it is there wherever these tests build.
fn setup_binary(test: &str, body: &str) -> Setup {
    let s = setup_with(test, body);
    let client = s.engine().join(CLIENT);
    let script = client.with_file_name("stand-in.sh");
    fs::rename(&client, &script).unwrap();
    let mut cc = Command::new("cc")
        .args(["-x", "c", "-o"])
        .arg(&client)
        .arg(format!("-DSCRIPT=\"{}\"", script.display()))
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()
        .expect("run cc");
    use std::io::Write as _;
    cc.stdin
        .take()
        .unwrap()
        .write_all(WRAPPER.as_bytes())
        .unwrap();
    assert!(cc.wait().unwrap().success(), "cc failed");
    s
}

/// A client that exits 3 on SIGTERM, so a game ended by a signal from outside bmac reads as crashed, and only a
/// stop through the bmac that started it reads as stopped.
const STOPPED_BY_BMAC: &str = "trap 'echo TERM >> signals; touch done; exit 3' TERM\n\
     echo $$ > pid\n\
     while :; do sleep 0.05; done\n";

fn record_path(setup: &Setup) -> PathBuf {
    setup.data.join(launch::RUNNING_FILE)
}

/// Waits until the launch has written its record.
fn wait_for_record(setup: &Setup) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !record_path(setup).exists() {
        assert!(Instant::now() < deadline, "the launch wrote no record");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn bmac_stop_with_no_game_running_says_so_and_exits_0() {
    let s = setup("stop-none");
    let output = bmac(&s, &["stop"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "no game is running\n"
    );
}

#[test]
fn bmac_stop_stops_a_game_another_bmac_started_which_exits_as_stopped() {
    let s = setup_binary("stop-other", STOPPED_BY_BMAC);
    let mut game = launch_in_background(&s);
    wait_for_record(&s);
    let output = bmac(&s, &["stop"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "stopped\n");
    assert!(!running(game.client), "the client is still running");
    assert!(!record_path(&s).exists());
    let (status, stderr) = finish(&mut game);
    assert_eq!(status.code(), Some(0), "{stderr}");
    assert!(closing_lines(&stderr).is_empty(), "{stderr}");
    assert_eq!(
        fs::read_to_string(client_dir(&s).join("signals")).unwrap(),
        "TERM\n"
    );
    assert_eq!(
        String::from_utf8(bmac(&s, &["stop"]).stdout).unwrap(),
        "no game is running\n"
    );
}

#[test]
fn a_second_launch_while_a_game_runs_is_refused_naming_the_profile() {
    let s = setup_binary("second", STOPPED_BY_BMAC);
    let mut game = launch_in_background(&s);
    wait_for_record(&s);
    let record = fs::read(record_path(&s)).unwrap();
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "bmac: a game is running for the profile \"p2\"; \"bmac stop\" stops it\n"
    );
    assert_eq!(fs::read_dir(s.data.join("logs/p2")).unwrap().count(), 1);
    assert_eq!(fs::read(record_path(&s)).unwrap(), record);
    assert!(running(game.client), "the first game ended");
    assert!(bmac(&s, &["stop"]).status.success());
    assert_eq!(finish(&mut game).0.code(), Some(0));
}

#[test]
fn a_version_is_not_deleted_while_a_game_runs() {
    let s = setup_binary("delete-playing", STOPPED_BY_BMAC);
    install(&s.data, "1.26.0.2");
    let mut game = launch_in_background(&s);
    wait_for_record(&s);
    let before = listing(&paths::versions_dir(&s.data));
    for version in ["1.26.71.1", "1.26.0.2"] {
        let output = bmac(&s, &["versions", "delete", version]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            "bmac: a game is running for the profile \"p2\"; \"bmac stop\" stops it\n"
        );
    }
    assert_eq!(listing(&paths::versions_dir(&s.data)), before);
    assert!(s.data.join("game-run/1.26.71.1").is_dir());
    assert!(running(game.client), "the refused delete ended the game");
    assert!(bmac(&s, &["stop"]).status.success());
    assert_eq!(finish(&mut game).0.code(), Some(0));
}

/// The test holds the claim a delete holds, and takes the version away as the delete does.
#[test]
fn a_launch_that_waited_for_a_delete_of_its_version_starts_nothing() {
    let s = setup_with("delete-waited", "touch started\n");
    let claim = launch::claim(&s.data).unwrap();
    let (mut launched, _, stderr) = launch_that_waits(&s);
    fs::remove_dir_all(paths::versions_dir(&s.data).join("1.26.71.1")).unwrap();
    drop(claim);
    assert_eq!(launched.wait().unwrap().code(), Some(1));
    let stderr = fs::read_to_string(stderr).unwrap();
    assert!(stderr.contains("1.26.71.1 is not installed"), "{stderr}");
    assert!(!client_dir(&s).join("started").exists());
    assert!(!record_path(&s).exists());
    assert!(!s.data.join("game-run/1.26.71.1").exists());
}

/// Starts `bmac launch p2` while something else holds the claim, and returns once it says that it waits. Its stdout and
/// stderr go to the files.
fn launch_that_waits(setup: &Setup) -> (Child, PathBuf, PathBuf) {
    let stdout = setup.data.with_file_name("bmac-stdout");
    let stderr = setup.data.with_file_name("bmac-stderr");
    let launched = bmac_command(setup, &["launch", "p2"])
        .stdout(fs::File::create(&stdout).unwrap())
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .expect("run bmac");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut said = String::new();
    while !said.contains("waiting") {
        assert!(Instant::now() < deadline, "the launch did not wait: {said}");
        thread::sleep(Duration::from_millis(10));
        said = fs::read_to_string(&stderr).unwrap();
    }
    (launched, stdout, stderr)
}

fn assert_refused_as_unknown(setup: &Setup, launched: (Child, PathBuf, PathBuf)) {
    let (mut launched, stdout, stderr) = launched;
    assert_eq!(launched.wait().unwrap().code(), Some(1));
    assert_eq!(fs::read_to_string(stdout).unwrap(), "");
    assert_eq!(
        fs::read_to_string(stderr).unwrap(),
        "bmac: waiting for another bmac\n\
         bmac: no profile has the id \"p2\"; \"bmac profiles list\" lists them\n"
    );
    assert_eq!(entries_of_p2(setup), Vec::<PathBuf>::new());
    assert!(!record_path(setup).exists());
    assert!(!setup.data.join("game-run").exists());
}

/// The test holds the lock on the profiles, so that the delete stops with the claim until the launch waits for it.
#[test]
fn a_launch_queued_behind_a_delete_of_its_profile_with_data_starts_nothing() {
    let s = setup("delete-queued");
    fs::create_dir_all(client_dir(&s).join("games")).unwrap();
    drop(launch::claim(&s.data).unwrap());
    let profiles = fs::File::open(&s.data).unwrap();
    profiles.lock().unwrap();
    let mut deleting = bmac_command(&s, &["profiles", "delete", "p2", "--with-data"])
        .spawn()
        .expect("run bmac");
    let deadline = Instant::now() + Duration::from_secs(10);
    let claim = s.data.join(".game-running.lock");
    while fs::File::open(&claim).unwrap().try_lock().is_ok() {
        assert!(Instant::now() < deadline, "the delete took no claim");
        thread::sleep(Duration::from_millis(10));
    }
    let launched = launch_that_waits(&s);
    drop(profiles);
    assert!(deleting.wait().unwrap().success());
    assert_refused_as_unknown(&s, launched);
}

#[test]
fn a_launch_that_waited_while_its_profile_was_deleted_starts_nothing() {
    let s = setup("delete-meanwhile");
    let claim = launch::claim(&s.data).unwrap();
    let launched = launch_that_waits(&s);
    let output = bmac(&s, &["profiles", "delete", "p2"]);
    assert!(output.status.success(), "{output:?}");
    drop(claim);
    assert_refused_as_unknown(&s, launched);
}

#[test]
fn a_launch_that_waited_starts_the_profile_as_it_was_changed_meanwhile() {
    let s = setup("changed-meanwhile");
    let claim = launch::claim(&s.data).unwrap();
    let (mut launched, stdout, stderr) = launch_that_waits(&s);
    for args in [
        &["profiles", "rename", "p2", "Renamed"][..],
        &["profiles", "set-window", "p2", "1600", "900"],
    ] {
        let output = bmac(&s, args);
        assert!(output.status.success(), "{output:?}");
    }
    drop(claim);
    let status = launched.wait().unwrap();
    assert_eq!(
        status.code(),
        Some(3),
        "{}",
        fs::read_to_string(stderr).unwrap()
    );
    let stdout = fs::read_to_string(stdout).unwrap();
    let expected = "arg -wt\narg Renamed\narg -ww\narg 1600\narg -wh\narg 900\n";
    assert!(stdout.contains(expected), "{stdout}");
}

#[test]
fn check_while_a_game_runs_names_its_profile_for_any_profile() {
    let s = setup_binary("check-playing", STOPPED_BY_BMAC);
    let mut game = launch_in_background(&s);
    wait_for_record(&s);
    for profile in ["p2", "p1"] {
        let output = bmac(&s, &["launch", profile, "--check"]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "a game is running for the profile \"p2\"; \"bmac stop\" stops it\n"
        );
    }
    assert!(running(game.client), "the check ended the game");
    assert!(bmac(&s, &["stop"]).status.success());
    assert_eq!(finish(&mut game).0.code(), Some(0));
    assert_eq!(
        String::from_utf8(bmac(&s, &["launch", "p2", "--check"]).stdout).unwrap(),
        "ready\n"
    );
}

#[test]
fn with_the_launching_bmac_gone_bmac_stop_stops_the_game_itself() {
    let s = setup_binary("stop-orphan", STOPPED_BY_BMAC);
    let mut game = launch_in_background(&s);
    wait_for_record(&s);
    kill(&["-KILL", &game.bmac.id().to_string()]);
    game.bmac.wait().unwrap();
    thread::sleep(Duration::from_millis(100));
    assert!(running(game.client), "the game ended with bmac");
    let output = bmac(&s, &["stop"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "stopped\n");
    assert!(!running(game.client), "the client is still running");
    assert!(!record_path(&s).exists());
    assert_eq!(
        fs::read_to_string(client_dir(&s).join("signals")).unwrap(),
        "TERM\n"
    );
}

/// `ps -o lstart` for `pid`, as bmac records it.
fn start_time(pid: u32) -> String {
    let output = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .env_clear()
        .envs([("LC_ALL", "C"), ("TZ", "UTC0")])
        .output()
        .unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_record_whose_pid_now_runs_another_program_is_never_signalled_and_does_not_block_a_launch() {
    let s = setup_with("reused", "exit 0\n");
    let mut other = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let _cleanup = KillOnDrop(other.id());
    let me = std::process::id();
    fs::write(
        record_path(&s),
        format!(
            "{{\"schema\":1,\"pid\":{},\"started\":\"{}\",\"profile\":\"p2\",\"log\":\"/nowhere.log\",\
             \"owner\":{me},\"owner_started\":\"{}\"}}",
            other.id(),
            start_time(other.id()),
            start_time(me)
        ),
    )
    .unwrap();
    let output = bmac(&s, &["stop"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "no game is running\n"
    );
    assert!(!record_path(&s).exists());
    thread::sleep(Duration::from_millis(100));
    assert!(
        other.try_wait().unwrap().is_none(),
        "bmac signalled another program"
    );
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(!record_path(&s).exists());
    let _ = other.kill();
    let _ = other.wait();
}

/// The helper bundle bmac builds for the engine's client, which a stand-in launch never builds.
fn bundle(setup: &Setup) -> PathBuf {
    launcher_core::gamebundle::bundle_dir(&setup.data)
}

#[test]
fn with_a_stand_in_check_is_ready_and_launch_runs_it_without_the_engine_or_launch_files() {
    let mut s = setup_binary(
        "stand-in",
        "for a in \"$@\"; do echo \"arg $a\"; done\n\
         echo \"XDG_DATA_HOME=$XDG_DATA_HOME\"\n\
         echo \"cwd $(pwd -P)\"\n",
    );
    let engine = s.engine();
    fs::remove_file(engine.join(BUILT_MARKER)).unwrap();
    fs::remove_file(
        engine
            .join(CLIENT)
            .with_file_name(launcher_core::gamebundle::SIGN_IN_HELPER),
    )
    .unwrap();
    fs::remove_dir_all(s.data.join(LAUNCH_FILES_DIR)).unwrap();
    let refused = bmac(&s, &["launch", "p2", "--check"]);
    assert!(!refused.status.success(), "{refused:?}");

    s.stand_in = Some(engine.join(CLIENT));
    let check = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(check.status.code(), Some(0), "{check:?}");
    assert_eq!(String::from_utf8(check.stdout).unwrap(), "ready\n");

    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let d = s.data.display();
    let log = log_path(&stdout);
    let lines: Vec<&str> = stdout.lines().skip(1).collect();
    let mut expected = vec![
        "arg -dg".to_owned(),
        format!("arg {d}/game-run/1.26.71.1"),
        "arg -dd".to_owned(),
        format!("arg {d}/profile-data/p2"),
        "arg -dc".to_owned(),
        format!("arg {d}/game-cache/p2"),
    ];
    expected.extend(
        ["-wt", "Survival", "-ww", "1280", "-wh", "720", "-m"].map(|arg| format!("arg {arg}")),
    );
    expected.push(format!("arg {d}/launch-files/mods"));
    expected.push(format!("XDG_DATA_HOME={d}/game-xdg/data"));
    expected.push(format!("cwd {d}/profile-data/p2"));
    assert_eq!(lines, expected);
    assert_eq!(
        fs::read_to_string(log).unwrap(),
        stdout.split_once('\n').unwrap().1
    );
    assert!(fs::symlink_metadata(engine.join("build/Frameworks/mvk-angle")).is_err());
    assert!(fs::symlink_metadata(bundle(&s)).is_err());
    assert!(!record_path(&s).exists());
}

#[test]
fn an_input_socket_reaches_the_game_for_that_launch_only() {
    let mut s = setup_binary(
        "input-socket",
        "for a in \"$@\"; do echo \"arg $a\"; done\n",
    );
    s.stand_in = Some(s.engine().join(CLIENT));
    let socket = s.data.with_file_name("input socket").display().to_string();
    let profiles = fs::read(s.data.join(PROFILES_FILE)).unwrap();
    let game_args = |extra: &[&str]| {
        let output = bmac(&s, &[&["launch", "p2"], extra].concat());
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        stdout.split_once('\n').unwrap().1.to_owned()
    };
    let without = game_args(&[]);
    assert!(without.starts_with("arg -dg\n"), "{without}");
    assert_eq!(
        game_args(&["--input-socket", &socket]),
        format!("{without}arg --input-socket\narg {socket}\n")
    );
    assert_eq!(game_args(&[]), without);
    assert_eq!(fs::read(s.data.join(PROFILES_FILE)).unwrap(), profiles);
}

#[test]
fn with_the_variable_a_stand_ins_check_names_missing_playfab_then_is_ready_without_the_engine() {
    let mut s = setup_binary("stand-in-files", "");
    let client = s.data.with_file_name("client");
    fs::copy(s.engine().join(CLIENT), &client).unwrap();
    fs::remove_dir_all(&s.cache).unwrap();
    s.stand_in = Some(client);
    let playfab = s.data.join(PLAYFAB);
    let away = playfab.with_extension("so.away");
    fs::rename(&playfab, &away).unwrap();

    let unset = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(unset.status.code(), Some(0), "{unset:?}");
    assert_eq!(String::from_utf8(unset.stdout).unwrap(), "ready\n");

    let check = || {
        bmac_command(&s, &["launch", "p2", "--check"])
            .env(launch::STAND_IN_CHECKS_FILES_ENV, "1")
            .output()
            .expect("run bmac")
    };
    let missing = check();
    assert_eq!(missing.status.code(), Some(1), "{missing:?}");
    assert_eq!(
        String::from_utf8(missing.stdout).unwrap(),
        format!("{PLAYFAB_MISSING}\n")
    );

    fs::rename(&away, &playfab).unwrap();
    let ready = check();
    assert_eq!(ready.status.code(), Some(0), "{ready:?}");
    assert_eq!(String::from_utf8(ready.stdout).unwrap(), "ready\n");
}

#[test]
fn a_stand_in_script_is_refused_naming_why() {
    let mut s = setup("stand-in-script");
    s.stand_in = Some(s.engine().join(CLIENT));
    let output = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.starts_with("BMAC_GAME_CLIENT names a script; it must be a compiled program"),
        "{stdout}"
    );
}

#[test]
fn bmac_stop_stops_a_stand_in_another_bmac_started_without_the_engine_or_launch_files() {
    let mut s = setup_binary("stand-in-stop", STOPPED_BY_BMAC);
    fs::remove_file(s.engine().join(BUILT_MARKER)).unwrap();
    fs::remove_dir_all(s.data.join(LAUNCH_FILES_DIR)).unwrap();
    s.stand_in = Some(s.engine().join(CLIENT));
    let mut game = launch_in_background(&s);
    wait_for_record(&s);
    let check = bmac(&s, &["launch", "p2", "--check"]);
    assert_eq!(
        String::from_utf8(check.stdout).unwrap(),
        "a game is running for the profile \"p2\"; \"bmac stop\" stops it\n"
    );
    let output = bmac(&s, &["stop"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "stopped\n");
    assert!(!running(game.client), "the stand-in is still running");
    assert!(!record_path(&s).exists());
    let (status, stderr) = finish(&mut game);
    assert_eq!(status.code(), Some(0), "{stderr}");
    assert!(fs::symlink_metadata(bundle(&s)).is_err());
}

/// launcher-core's `examples/fake_game.rs`, built once for the whole test binary. Cargo prints the built
/// executable's path, wherever its build folder is.
fn fake_game() -> &'static Path {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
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
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .find(|message| {
                message["reason"] == "compiler-artifact" && message["target"]["name"] == "fake_game"
            })
            .and_then(|message| message["executable"].as_str().map(PathBuf::from))
            .expect("cargo named no fake_game executable")
    })
}

const FAKE_LINES: &str = "Loaded Minecraft library\n[GL] Version: OpenGL ES 3.1 (stand-in)\n";

/// A data folder with `p2` on an installed 1.26.71.1, and `fake_game` as the stand-in. No engine and no launch
/// files: a stand-in launch never looks at them.
fn setup_fake_game(test: &str) -> Setup {
    let mut s = setup(test);
    fs::remove_dir_all(&s.cache).unwrap();
    fs::remove_dir_all(s.data.join(LAUNCH_FILES_DIR)).unwrap();
    s.stand_in = Some(fake_game().to_path_buf());
    s
}

/// `bmac launch p2` in a process group of its own with `env` added, its stdout and stderr in files, once fake_game
/// has printed its first lines. Until then it may not yet watch for SIGTERM, which would end it by the signal.
fn launch_fake_game(setup: &Setup, env: &[(&str, &str)]) -> (Child, PathBuf, PathBuf) {
    let stdout = setup.data.with_file_name("bmac-stdout");
    let stderr = setup.data.with_file_name("bmac-stderr");
    let bmac = bmac_command(setup, &["launch", "p2"])
        .envs(env.iter().copied())
        .stdout(fs::File::create(&stdout).unwrap())
        .stderr(fs::File::create(&stderr).unwrap())
        .process_group(0)
        .spawn()
        .expect("run bmac");
    wait_for_record(setup);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !fs::read_to_string(&stdout).unwrap().ends_with(FAKE_LINES) {
        assert!(
            Instant::now() < deadline,
            "fake_game printed no first lines"
        );
        thread::sleep(Duration::from_millis(10));
    }
    (bmac, stdout, stderr)
}

/// Waits for `bmac` to exit, killing it and the game after `limit`.
fn exit_within(bmac: &mut Child, game: u32, limit: Duration) -> ExitStatus {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = bmac.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            let _ = bmac.kill();
            let _ = Command::new("kill")
                .args(["-KILL", &game.to_string()])
                .status();
            panic!("bmac did not exit within {limit:?}");
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn recorded_pid(setup: &Setup) -> u32 {
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(record_path(setup)).unwrap()).unwrap();
    u32::try_from(record["pid"].as_u64().unwrap()).unwrap()
}

#[test]
fn bmac_launch_runs_fake_game_which_logs_ticks_and_bmac_stop_ends_with_exit_0() {
    let s = setup_fake_game("fake-game");
    let (mut launched, stdout, stderr) = launch_fake_game(&s, &[]);
    let game = recorded_pid(&s);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !fs::read_to_string(&stdout).unwrap().contains("\ntick 1\n") {
        assert!(Instant::now() < deadline, "fake_game printed no tick");
        thread::sleep(Duration::from_millis(20));
    }
    let output = bmac(&s, &["stop"]);
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "stopped\n");
    let status = exit_within(&mut launched, game, Duration::from_secs(5));
    let stderr = fs::read_to_string(stderr).unwrap();
    assert_eq!(status.code(), Some(0), "{stderr}");
    assert!(closing_lines(&stderr).is_empty(), "{stderr}");
    assert!(!running(game), "fake_game is still running");
    assert!(!record_path(&s).exists());

    let stdout = fs::read_to_string(stdout).unwrap();
    let log = fs::read_to_string(log_path(&stdout)).unwrap();
    assert!(log.starts_with(&format!("{FAKE_LINES}tick 1\n")), "{log}");
    assert_eq!(stdout.split_once('\n').unwrap().1, log);
    assert!(fs::symlink_metadata(bundle(&s)).is_err());
}

/// The entries in the data folder with a part of their path that is `p2`.
fn entries_of_p2(setup: &Setup) -> Vec<PathBuf> {
    let mut found = listing(&setup.data);
    found.retain(|path| path.iter().any(|part| part == "p2"));
    found
}

#[test]
fn a_profile_that_ran_is_deleted_with_all_the_launch_made_for_it_but_not_while_it_runs() {
    let s = setup_fake_game("fake-game-delete");
    let (mut launched, _, _) = launch_fake_game(&s, &[]);
    let game = recorded_pid(&s);
    let made = entries_of_p2(&s);
    for folder in paths::PROFILE_FOLDERS {
        assert!(made.contains(&s.data.join(folder).join("p2")), "{folder}");
    }
    let delete = ["profiles", "delete", "p2", "--with-data"];
    let output = bmac(&s, &delete);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "bmac: a game is running for the profile \"p2\"; \"bmac stop\" stops it\n"
    );
    assert_eq!(entries_of_p2(&s), made);

    assert!(bmac(&s, &["stop"]).status.success());
    exit_within(&mut launched, game, Duration::from_secs(5));
    let output = bmac(&s, &delete);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(entries_of_p2(&s), Vec::<PathBuf>::new());
    assert!(paths::versions_dir(&s.data).join("1.26.71.1").is_dir());
    let output = bmac(&s, &["launch", "p2"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(entries_of_p2(&s), Vec::<PathBuf>::new());
}

#[test]
fn fake_game_exit_ends_bmac_with_that_code_after_its_first_lines() {
    let s = setup_fake_game("fake-game-exit");
    let output = bmac_command(&s, &["launch", "p2"])
        .env("FAKE_GAME_EXIT", "5")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(5), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.split_once('\n').unwrap().1, FAKE_LINES);
    assert_eq!(
        closing_lines(&String::from_utf8(output.stderr).unwrap()),
        ["bmac: crashed: the game exited with code 5"]
    );
}

#[test]
fn a_silent_fake_game_leaves_an_empty_log() {
    let s = setup_fake_game("fake-game-silent");
    let output = bmac_command(&s, &["launch", "p2"])
        .envs([("FAKE_GAME_SILENT", "1"), ("FAKE_GAME_EXIT", "0")])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert_eq!(fs::read_to_string(log_path(&stdout)).unwrap(), "");
}

/// Takes the stop's whole grace period, [`launch::STOP_GRACE`], before the kill.
#[test]
fn a_fake_game_that_ignores_sigterm_is_killed_after_the_grace_period() {
    let s = setup_fake_game("fake-game-ignore");
    let (mut bmac, _, stderr) = launch_fake_game(&s, &[("FAKE_GAME_IGNORE_TERM", "1")]);
    let game = recorded_pid(&s);
    let begun = Instant::now();
    kill(&["-TERM", &bmac.id().to_string()]);
    let status = exit_within(
        &mut bmac,
        game,
        launch::STOP_GRACE + Duration::from_secs(10),
    );
    let stderr = fs::read_to_string(stderr).unwrap();
    assert_eq!(status.code(), Some(0), "{stderr}");
    assert!(
        begun.elapsed() >= launch::STOP_GRACE,
        "{:?}",
        begun.elapsed()
    );
    assert!(!running(game), "fake_game outlived the kill");
    assert!(!record_path(&s).exists());
}

#[test]
fn fake_game_exits_0_on_sigterm_after_its_first_lines() {
    let mut game = Command::new(fake_game())
        .stdout(Stdio::piped())
        .spawn()
        .expect("run fake_game");
    let mut stdout = game.stdout.take().unwrap();
    let mut read = Vec::new();
    let mut buffer = [0u8; 256];
    while !read.ends_with(FAKE_LINES.as_bytes()) {
        let count = stdout.read(&mut buffer).unwrap();
        assert!(
            count > 0,
            "fake_game closed its output after {:?}",
            String::from_utf8_lossy(&read)
        );
        read.extend_from_slice(&buffer[..count]);
    }
    assert_eq!(read, FAKE_LINES.as_bytes());
    kill(&["-TERM", &game.id().to_string()]);
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = game.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = game.kill();
            panic!("fake_game did not exit on SIGTERM");
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(0), "{status:?}");
}
