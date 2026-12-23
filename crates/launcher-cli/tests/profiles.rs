//! Runs `bmac profiles ...` with `BMAC_DATA_DIR` pointing at a temp folder.
//!
//! Debug builds only: a release binary ignores the data folder override and would read the real folder.
#![cfg(debug_assertions)]

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::content::fixture::FakeGame;
use launcher_core::paths;
use launcher_core::profiles::PROFILES_FILE;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-cli-profiles-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A version folder as an extraction leaves it, with empty stand-ins for the two files the listing checks.
fn install(data_dir: &Path, name: &str) {
    let folder = paths::versions_dir(data_dir).join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
}

fn bmac(data_dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(args)
        .env(paths::DATA_DIR_ENV, data_dir)
        .output()
        .expect("run bmac")
}

/// Runs `args`, checks it succeeds, and returns its stdout after checking no path is in it.
fn ok(data_dir: &Path, args: &[&str]) -> String {
    let output = bmac(data_dir, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(!stdout.contains(&*data_dir.to_string_lossy()), "{stdout}");
    assert!(!stdout.contains(PROFILES_FILE), "{stdout}");
    stdout
}

/// Runs `args`, checks it fails with nothing on stdout, and returns its stderr after checking no path is in it.
fn fails(data_dir: &Path, args: &[&str]) -> String {
    let output = bmac(data_dir, args);
    assert!(!output.status.success(), "{args:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains(&*data_dir.to_string_lossy()), "{stderr}");
    stderr
}

#[test]
fn list_on_a_fresh_data_folder_prints_the_default_profile() {
    let data = scratch("fresh");
    install(&data, "1.21.72.01");
    assert_eq!(
        ok(&data, &["profiles", "list"]),
        "p1\tDefault\t1.21.72.01\n"
    );
    assert!(data.join(PROFILES_FILE).is_file());
}

#[test]
fn list_json_prints_ids_names_versions_and_windows() {
    let data = scratch("json");
    ok(
        &data,
        &["profiles", "create", "Survival", "--version", "1.21.72.01"],
    );
    ok(&data, &["profiles", "set-window", "p2", "1600", "900"]);
    assert_eq!(
        ok(&data, &["profiles", "list", "--json"]),
        "[{\"id\":\"p1\",\"name\":\"Default\",\"version\":null,\"window\":null},\
         {\"id\":\"p2\",\"name\":\"Survival\",\"version\":\"1.21.72.01\",\
         \"window\":{\"width\":1600,\"height\":900}}]\n"
    );
}

#[test]
fn every_operation_reaches_the_store() {
    let data = scratch("operations");
    assert_eq!(
        ok(&data, &["profiles", "create", "  Survival  "]),
        "p2\tSurvival\t-\n"
    );
    assert_eq!(
        ok(
            &data,
            &["profiles", "create", "Creative", "--version", "1.21.80.3"]
        ),
        "p3\tCreative\t1.21.80.3\n"
    );
    assert_eq!(
        ok(&data, &["profiles", "rename", "p2", "Hardcore"]),
        "p2\tHardcore\t-\n"
    );
    assert_eq!(
        ok(&data, &["profiles", "set-version", "p2", "1.21.72.01"]),
        "p2\tHardcore\t1.21.72.01\n"
    );
    assert_eq!(ok(&data, &["profiles", "delete", "p1"]), "deleted p1\n");
    assert_eq!(
        ok(&data, &["profiles", "list"]),
        "p2\tHardcore\t1.21.72.01\np3\tCreative\t1.21.80.3\n"
    );
}

#[test]
fn duplicate_prints_the_new_profile_and_keeps_the_version_and_window() {
    let data = scratch("duplicate");
    ok(
        &data,
        &["profiles", "create", "Survival", "--version", "1.21.72.01"],
    );
    ok(&data, &["profiles", "set-window", "p2", "1600", "900"]);
    assert_eq!(
        ok(&data, &["profiles", "duplicate", "p2"]),
        "p3\tSurvival copy\t1.21.72.01\n"
    );
    assert_eq!(
        ok(&data, &["profiles", "duplicate", "p1"]),
        "p4\tDefault copy\t-\n"
    );
    let window = "{\"width\":1600,\"height\":900}";
    assert_eq!(
        ok(&data, &["profiles", "list", "--json"]),
        format!(
            "[{{\"id\":\"p1\",\"name\":\"Default\",\"version\":null,\"window\":null}},\
             {{\"id\":\"p2\",\"name\":\"Survival\",\"version\":\"1.21.72.01\",\"window\":{window}}},\
             {{\"id\":\"p3\",\"name\":\"Survival copy\",\"version\":\"1.21.72.01\",\"window\":{window}}},\
             {{\"id\":\"p4\",\"name\":\"Default copy\",\"version\":null,\"window\":null}}]\n"
        )
    );
}

#[test]
fn duplicating_an_unknown_id_fails_and_leaves_the_file_as_it_is() {
    let data = scratch("duplicate-unknown");
    let bytes =
        br#"{"schema":1,"next_id":2,"profiles":[{"id":"p1","name":"Default","version":null}]}"#;
    fs::write(data.join(PROFILES_FILE), bytes).unwrap();
    assert_eq!(
        fails(&data, &["profiles", "duplicate", "p9"]),
        "bmac: no profile has the id \"p9\"\n"
    );
    assert_eq!(fs::read(data.join(PROFILES_FILE)).unwrap(), bytes);
}

/// Gives the profile `id` the world `world`, and a file a duplicate must leave out.
fn add_world(data_dir: &Path, id: &str, world: &str) {
    let profile = paths::profile_data_dir(data_dir, id);
    let folder = profile.join("games/com.mojang/minecraftWorlds").join(world);
    fs::create_dir_all(folder.join("db")).unwrap();
    fs::write(folder.join("db/CURRENT"), b"MANIFEST-000001\n").unwrap();
    fs::write(folder.join("levelname.txt"), format!("World {world}")).unwrap();
    fs::write(profile.join("token.dat"), b"sign-in").unwrap();
}

/// The names of the worlds `bmac content worlds` lists for the profile `id`.
fn worlds(data_dir: &Path, id: &str) -> Vec<String> {
    ok(data_dir, &["content", "worlds", id])
        .lines()
        .map(|line| line.split('\t').nth(1).unwrap().to_owned())
        .collect()
}

#[test]
fn duplicate_copies_the_worlds_but_not_the_rest_of_the_data_folder() {
    let data = scratch("duplicate-worlds");
    ok(&data, &["profiles", "list"]);
    add_world(&data, "p1", "one");
    assert_eq!(
        ok(&data, &["profiles", "duplicate", "p1"]),
        "p2\tDefault copy\t-\n"
    );
    assert_eq!(worlds(&data, "p2"), ["World one"]);
    let copy = paths::profile_data_dir(&data, "p2");
    assert_eq!(
        fs::read(copy.join("games/com.mojang/minecraftWorlds/one/db/CURRENT")).unwrap(),
        b"MANIFEST-000001\n"
    );
    assert!(!copy.join("token.dat").exists());
}

#[test]
fn duplicate_is_refused_while_a_game_runs_and_when_the_worlds_hold_a_link() {
    let data = scratch("duplicate-refused");
    ok(&data, &["profiles", "list"]);
    add_world(&data, "p1", "one");
    let game = FakeGame::start(&data, "p1");
    let stderr = fails(&data, &["profiles", "duplicate", "p1"]);
    assert!(stderr.contains("bmac stop"), "{stderr}");
    drop(game);

    let link =
        paths::profile_data_dir(&data, "p1").join("games/com.mojang/minecraftWorlds/one/linked");
    std::os::unix::fs::symlink("/private/etc", &link).unwrap();
    assert_eq!(
        fails(&data, &["profiles", "duplicate", "p1"]),
        "bmac: the profile was not duplicated: \"minecraftWorlds/one/linked\" in the profile's game data is a \
         symbolic link, or neither a file nor a folder; bmac cannot copy it\n"
    );
    assert_eq!(ok(&data, &["profiles", "list"]), "p1\tDefault\t-\n");
    assert!(!paths::profile_data_dir(&data, "p2").exists());
}

/// Every file under `folder` with its bytes, but the locks and the profiles file, by its path from there.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                waiting.push(path);
            } else if !path.ends_with(PROFILES_FILE) && !path.ends_with(".game-running.lock") {
                let name = path.strip_prefix(folder).unwrap().to_owned();
                found.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// A data folder with `p1` and `p2`, each with a world, a log and a cache, and a version and a launch file. Also the
/// files that are not `p2`'s.
fn data_to_delete_from(test: &str) -> (PathBuf, BTreeMap<PathBuf, Vec<u8>>) {
    let data = scratch(test);
    install(&data, "1.26.71.1");
    let file = data.join("launch-files/mods/libmcpelauncher-updates.so");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, b"mod").unwrap();
    ok(&data, &["profiles", "create", "Survival"]);
    for id in ["p1", "p2"] {
        add_world(&data, id, "one");
        for folder in ["logs", "game-cache"] {
            let folder = data.join(folder).join(id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("file"), id).unwrap();
        }
    }
    let mut others = files(&data);
    others.retain(|path, _| !path.iter().any(|part| part == "p2"));
    (data, others)
}

#[test]
fn delete_leaves_the_data_unless_with_data_is_given() {
    let (data, _) = data_to_delete_from("delete-keeps");
    let before = files(&data);
    assert_eq!(ok(&data, &["profiles", "delete", "p2"]), "deleted p2\n");
    assert_eq!(files(&data), before);

    for args in [&["--with-data=false"][..], &["--with"], &["--data"]] {
        fails(&data, &[&["profiles", "delete", "p1"], args].concat());
    }
    assert_eq!(files(&data), before);
}

#[test]
fn delete_with_data_removes_the_profiles_files_and_no_others() {
    let (data, others) = data_to_delete_from("delete-with-data");
    assert_eq!(
        ok(&data, &["profiles", "delete", "p2", "--with-data"]),
        "deleted p2\n"
    );
    assert_eq!(ok(&data, &["profiles", "list"]), "p1\tDefault\t1.26.71.1\n");
    assert_eq!(files(&data), others);
    for folder in paths::PROFILE_FOLDERS {
        assert!(!data.join(folder).join("p2").exists());
    }

    // The same call again, and the last profile.
    assert_eq!(
        fails(&data, &["profiles", "delete", "p2", "--with-data"]),
        "bmac: no profile has the id \"p2\"\n"
    );
    assert_eq!(
        fails(&data, &["profiles", "delete", "p1", "--with-data"]),
        "bmac: the last profile cannot be deleted\n"
    );
    assert_eq!(files(&data), others);
    assert_eq!(worlds(&data, "p1"), ["World one"]);
}

#[test]
fn delete_with_data_is_refused_for_a_linked_folder() {
    let (data, _) = data_to_delete_from("delete-linked");
    let outside = scratch("delete-linked-outside");
    let folder = paths::profile_data_dir(&data, "p2");
    let real = outside.join("p2");
    fs::rename(&folder, &real).unwrap();
    std::os::unix::fs::symlink(&real, &folder).unwrap();
    let before = files(&real);
    assert_eq!(
        fails(&data, &["profiles", "delete", "p2", "--with-data"]),
        "bmac: the profile was not deleted: \"profile-data/p2\" in the data folder is a symbolic link, and bmac \
         deletes a profile's data only from a real folder\n"
    );
    assert_eq!(files(&real), before);
    assert_eq!(ok(&data, &["profiles", "list"]).lines().count(), 2);
}

#[test]
fn processes_that_add_profiles_at_once_never_share_an_id_or_a_folder() {
    let data = scratch("at-once");
    ok(&data, &["profiles", "create", "Survival"]);
    add_world(&data, "p1", "one");
    add_world(&data, "p2", "two");
    let calls: [(&[&str], &[&str]); 3] = [
        (&["profiles", "duplicate", "p1"], &["World one"]),
        (&["profiles", "duplicate", "p2"], &["World two"]),
        (&["profiles", "create", "New"], &[]),
    ];
    let running: Vec<(Child, &[&str])> = (0..24)
        .map(|n| {
            let (args, worlds) = calls[n % calls.len()];
            let child = Command::new(env!("CARGO_BIN_EXE_bmac"))
                .args(args)
                .env(paths::DATA_DIR_ENV, &data)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            (child, worlds)
        })
        .collect();
    let mut ids = HashSet::new();
    for (child, expected) in running {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let line = String::from_utf8(output.stdout).unwrap();
        assert!(
            ok(&data, &["profiles", "list"]).contains(&line),
            "{line:?} is not in the list"
        );
        let id = line.split('\t').next().unwrap().to_owned();
        assert_eq!(worlds(&data, &id), expected, "{id}");
        assert!(ids.insert(id), "{line:?} came twice");
    }
    assert_eq!(ok(&data, &["profiles", "list"]).lines().count(), 26);
}

#[test]
fn set_window_saves_a_size_within_the_limits_and_default_clears_it() {
    let data = scratch("window");
    let window = || {
        let json = ok(&data, &["profiles", "list", "--json"]);
        let profiles: serde_json::Value = serde_json::from_str(&json).unwrap();
        profiles[0]["window"].clone()
    };
    for (width, height) in [("640", "360"), ("7680", "4320"), ("1600", "900")] {
        assert_eq!(
            ok(&data, &["profiles", "set-window", "p1", width, height]),
            "p1\tDefault\t-\n"
        );
        assert_eq!(
            window().to_string(),
            format!("{{\"height\":{height},\"width\":{width}}}")
        );
    }
    let before = fs::read(data.join(PROFILES_FILE)).unwrap();
    for (width, height) in [
        ("639", "360"),
        ("640", "359"),
        ("7681", "4320"),
        ("7680", "4321"),
        ("0", "0"),
    ] {
        let stderr = fails(&data, &["profiles", "set-window", "p1", width, height]);
        assert_eq!(stderr, "bmac: a window size is from 640x360 to 7680x4320\n");
    }
    for args in [
        &["1600"][..],
        &[],
        &["1600", "900", "--default"],
        &["1600", "wide"],
        &["1600", "-900"],
        &["1600", "99999999999"],
    ] {
        fails(&data, &[&["profiles", "set-window", "p1"], args].concat());
    }
    let stderr = fails(&data, &["profiles", "set-window", "p9", "1600", "900"]);
    assert!(stderr.contains("no profile has the id \"p9\""), "{stderr}");
    assert_eq!(fs::read(data.join(PROFILES_FILE)).unwrap(), before);

    ok(&data, &["profiles", "set-window", "p1", "--default"]);
    assert_eq!(window(), serde_json::Value::Null);
}

#[test]
fn refused_calls_exit_non_zero_and_say_why() {
    let data = scratch("refused");
    let cases: [(&[&str], &str); 5] = [
        (&["profiles", "create", "   "], "1 to 40 characters"),
        (
            &["profiles", "create", "Name", "--version", "../x"],
            "not a plain version name",
        ),
        (
            &["profiles", "rename", "p9", "Name"],
            "no profile has the id \"p9\"",
        ),
        (
            &["profiles", "set-version", "p1", "1.21/72"],
            "not a plain version name",
        ),
        (
            &["profiles", "delete", "p1"],
            "the last profile cannot be deleted",
        ),
    ];
    for (args, expected) in cases {
        let stderr = fails(&data, args);
        assert!(stderr.contains(expected), "{args:?}: {stderr}");
    }
    assert_eq!(ok(&data, &["profiles", "list"]), "p1\tDefault\t-\n");
}

#[test]
fn a_newer_file_is_reported_and_left_as_it_is() {
    let data = scratch("newer");
    let bytes = br#"{"schema":3,"profiles":[]}"#;
    fs::write(data.join(PROFILES_FILE), bytes).unwrap();
    for args in [
        &["profiles", "list"][..],
        &["profiles", "create", "New"],
        &["profiles", "delete", "p1"],
        &["profiles", "set-window", "p1", "1600", "900"],
    ] {
        let stderr = fails(&data, args);
        assert!(stderr.contains("schema 3"), "{args:?}: {stderr}");
    }
    assert_eq!(fs::read(data.join(PROFILES_FILE)).unwrap(), bytes);
}

#[test]
fn profiles_fails_on_a_relative_data_folder() {
    let stderr = fails(Path::new("relative-data"), &["profiles", "list"]);
    assert!(stderr.contains("must be an absolute path"), "{stderr}");
    assert!(!Path::new("relative-data").exists());
}
