//! Runs `bmac launch ...` with `BMAC_DATA_DIR` and `BMAC_CORE_CACHE` pointing at temp folders, and a stand-in
//! client that prints what it was started with.
//!
//! Debug builds only: a release binary ignores both overrides and would read the real folders.
#![cfg(debug_assertions)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::launch::{self, BUILT_MARKER, CLIENT, LAUNCH_FILES_DIR, REQUIRED_LAUNCH_FILES};
use launcher_core::paths;
use launcher_core::profiles::PROFILES_FILE;

struct Setup {
    data: PathBuf,
    cache: PathBuf,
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
        fs::write(path, b"").unwrap();
    }
    let setup = Setup {
        data,
        cache: root.join("core"),
        _scratch: scratch,
    };
    let client = setup.engine().join(CLIENT);
    script(
        &client,
        "for a in \"$@\"; do echo \"arg $a\"; done\n\
         echo \"XDG_DATA_HOME=$XDG_DATA_HOME\"\n\
         echo \"cwd $(pwd -P)\"\n\
         exit 3\n",
    );
    script(
        &client.with_file_name(launcher_core::gamebundle::SIGN_IN_HELPER),
        "",
    );
    fs::write(setup.engine().join(BUILT_MARKER), b"").unwrap();
    setup
}

fn bmac(setup: &Setup, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(args)
        .env(paths::DATA_DIR_ENV, &setup.data)
        .env(launch::CORE_CACHE_ENV, &setup.cache)
        .output()
        .expect("run bmac")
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
fn dry_run_refuses_a_missing_launch_file_and_writes_nothing() {
    let s = setup("missing");
    fs::remove_file(
        s.data
            .join(LAUNCH_FILES_DIR)
            .join("mods/patches/libPlayFabMultiplayer.so"),
    )
    .unwrap();
    let root = s.data.parent().unwrap().to_path_buf();
    let before = listing(&root);
    let output = bmac(&s, &["launch", "p2", "--dry-run"]);
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("launch-files/mods/patches/libPlayFabMultiplayer.so is missing"),
        "{stderr}"
    );
    assert_eq!(listing(&root), before);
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
    assert!(stderr.contains("exited with code 3"), "{stderr}");
    assert_eq!(
        fs::read_link(s.engine().join("build/Frameworks/mvk-angle")).unwrap(),
        s.data.join("launch-files/mvk-angle")
    );
}
