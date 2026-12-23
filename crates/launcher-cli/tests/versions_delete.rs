//! Runs `bmac versions delete` with `BMAC_DATA_DIR` pointing at a temp folder.
//!
//! Debug builds only: a release binary ignores the data folder override and would delete from the real folder.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::launch;
use launcher_core::paths;
use launcher_core::profiles::PROFILES_FILE;

const PROFILES: &str = "{\"schema\":1,\"next_id\":2,\"profiles\":[\
     {\"id\":\"p1\",\"name\":\"Survival\",\"version\":\"1.26.71.1\"}]}";
const WORLD: &str = "profile-data/p1/games/com.mojang/minecraftWorlds/w1/level.dat";

/// A test's data folder, removed when the test ends, passed or failed.
struct Data(PathBuf);

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 1.26.71.1, which `p1` uses, and 1.26.0.2 installed, with empty stand-ins for the two files the listing checks, and
/// a world.
fn setup(test: &str) -> Data {
    let dir = std::env::temp_dir().join(format!("bmac-cli-delete-{}-{test}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let data = Data(dir);
    for name in ["1.26.71.1", "1.26.0.2"] {
        let folder = paths::versions_dir(&data.0).join(name);
        write(&folder.join(GAME_LIBRARY), "");
        write(&folder.join(MANIFEST_ENTRY), "");
        write(&data.0.join("game-run").join(name).join("lib/a"), "");
    }
    write(&data.0.join(PROFILES_FILE), PROFILES);
    write(&data.0.join(WORLD), "world");
    data
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn bmac(data: &Data, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(args)
        .env(paths::DATA_DIR_ENV, &data.0)
        .env(launch::CORE_CACHE_ENV, data.0.join("core"))
        .env_remove(launch::GAME_CLIENT_ENV)
        .env_remove(launch::LAUNCH_HASHES_ENV)
        .output()
        .expect("run bmac")
}

fn installed(data: &Data) -> String {
    let output = bmac(data, &["versions", "installed"]);
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn versions_delete_removes_the_version_and_its_profile_reads_as_not_installed() {
    let data = setup("deletes");
    assert_eq!(installed(&data), "1.26.71.1\n1.26.0.2\n");

    let output = bmac(&data, &["versions", "delete", "1.26.71.1"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "deleted\n");
    assert!(output.stderr.is_empty(), "{output:?}");

    assert_eq!(installed(&data), "1.26.0.2\n");
    let output = bmac(&data, &["launch", "p1", "--check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "1.26.71.1 is not installed; \"bmac versions download 1.26.71.1\" installs it\n"
    );
    for (folder, left) in [("versions", "1.26.0.2"), ("game-run", "1.26.0.2")] {
        let names: Vec<_> = fs::read_dir(data.0.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, [left], "{folder}");
    }
    assert_eq!(
        fs::read_to_string(data.0.join(PROFILES_FILE)).unwrap(),
        PROFILES
    );
    assert_eq!(fs::read_to_string(data.0.join(WORLD)).unwrap(), "world");
}

#[test]
fn versions_delete_refuses_a_name_that_is_not_an_installed_version() {
    let data = setup("refuses");
    for (name, reason) in [
        (
            "1.26.71.2",
            "1.26.71.2 is not installed; \"bmac versions installed\" lists the versions that are",
        ),
        ("../profile-data", "the version name is not a plain name"),
    ] {
        let output = bmac(&data, &["versions", "delete", name]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!("bmac: {reason}\n")
        );
    }
    assert_eq!(installed(&data), "1.26.71.1\n1.26.0.2\n");
    assert!(data.0.join(WORLD).is_file());
}

/// The pid of a process that has exited.
fn dead_pid() -> u32 {
    let mut child = Command::new("/usr/bin/true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

#[test]
fn versions_delete_removes_what_a_killed_delete_or_download_left() {
    let data = setup("leftovers");
    let versions = paths::versions_dir(&data.0);
    let plant = |name: String| {
        write(&versions.join(&name).join("assets/a.json"), "left");
        versions.join(name)
    };
    // Of this test's process, as if a running app had left it.
    let of_running = |n| format!(".extract-1.26.80.1-{}-{n}-aside", std::process::id());
    let extracting = plant(format!(".extract-1.26.80.1-{}-0", std::process::id()));

    let left = [
        plant(of_running(0)),
        plant(format!(".extract-1.0-{}-0", dead_pid())),
    ];
    let output = bmac(&data, &["versions", "delete", "1.26.71.1"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(left.iter().all(|folder| !folder.exists()));

    let left = plant(of_running(1));
    let output = bmac(&data, &["versions", "delete", "1.26.71.1"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "bmac: 1.26.71.1 is not installed; \"bmac versions installed\" lists the versions that are\n"
    );
    assert!(!left.exists());

    assert!(extracting.join("assets/a.json").is_file());
    assert_eq!(installed(&data), "1.26.0.2\n");
}

#[test]
fn versions_delete_refuses_a_linked_data_folder_however_its_path_ends() {
    let data = setup("linked-data");
    let left = paths::versions_dir(&data.0).join(".extract-1.0-1-0-aside/a.json");
    write(&left, "left");
    let link = Data(data.0.with_extension("link"));
    std::os::unix::fs::symlink(&data.0, &link.0).unwrap();
    for end in ["", "/", "/.", "/./"] {
        let mut path = link.0.clone().into_os_string();
        path.push(end);
        let output = Command::new(env!("CARGO_BIN_EXE_bmac"))
            .args(["versions", "delete", "1.26.71.1"])
            .env(paths::DATA_DIR_ENV, path)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{end:?}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "bmac: the data folder is a symbolic link; bmac deletes game versions only from a real folder\n",
            "{end:?}"
        );
    }
    fs::remove_file(&link.0).unwrap();
    assert!(left.is_file());
    assert_eq!(installed(&data), "1.26.71.1\n1.26.0.2\n");
}
