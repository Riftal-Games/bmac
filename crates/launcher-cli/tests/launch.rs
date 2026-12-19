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
    _scratch: Scratch,
}

impl Setup {
    fn engine(&self) -> PathBuf {
        self.cache.join(launch::core_commit())
    }
}

/// Not `temp_dir()`: its path on macOS is long enough to push the client's socket past the 103-byte limit.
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
    let dir = Path::new("/tmp")
        .join(format!("bmac-cli-launch-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    Scratch(fs::canonicalize(dir).unwrap())
}

fn install(data: &Path, name: &str) {
    let folder = paths::versions_dir(data).join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(library.with_file_name("libmaesdk.so"), b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
}

/// The start of an arm64 shared library's ELF header, up to and including `e_machine`: the compatibility mod has no
/// fixed hash and is checked for this alone.
const ARM64_ELF: [u8; 20] = [
    0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 183, 0,
];

const MOD: &str = "mods/libmcpelauncher-updates.so";
const PLAYFAB: &str = "launch-files/mods/patches/libPlayFabMultiplayer.so";

/// The files 1.26.71.1's recipe checks by hash, under the data folder.
const HASHED: [&str; 6] = [
    "launch-files/mvk-angle/libEGL.dylib",
    "launch-files/mvk-angle/libGLESv2.dylib",
    "launch-files/mvk-angle/libMoltenVK.dylib",
    "launch-files/mvk-angle/MoltenVK_icd.json",
    PLAYFAB,
    "versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so",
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
    install(&data, "1.26.0.2");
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
        let contents = if file == MOD {
            ARM64_ELF.to_vec()
        } else {
            file.as_bytes().to_vec()
        };
        fs::write(path, contents).unwrap();
    }
    let hashes = root.join("hashes.txt");
    write_hashes(&data, &hashes);
    let setup = Setup {
        data,
        cache: root.join("core"),
        hashes,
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

const PLAYFAB_MISSING: &str = "a launch file is missing: PlayFab (libPlayFabMultiplayer.so); see docs/manual/M1-launch-files.md";
const PLAYFAB_WRONG: &str = "a launch file is not the expected build: PlayFab (libPlayFabMultiplayer.so); see \
     docs/manual/M1-launch-files.md";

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
        "a launch file is not the expected build: graphics (libEGL.dylib); see docs/manual/M1-launch-files.md\n"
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
