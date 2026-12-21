//! Runs `bmac content ...` with `BMAC_DATA_DIR` pointing at a temp folder.
//!
//! Debug builds only: a release binary ignores the data folder override and would read the real folder.
#![cfg(debug_assertions)]

use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, UNIX_EPOCH};

use launcher_core::paths;
use launcher_core::profiles;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-cli-content-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A data folder with profiles `p1` and `p2`.
fn data_with_profiles(test: &str) -> PathBuf {
    let data = scratch(test);
    profiles::create(&data, "Survival", None).unwrap();
    data
}

fn worlds_dir(data: &Path) -> PathBuf {
    paths::profile_data_dir(data, "p2").join("games/com.mojang/minecraftWorlds")
}

/// A world folder `id` in `p2` named `name`, saved `played` seconds after 1970, with an icon when `icon`.
fn world(data: &Path, id: &str, name: &str, played: Option<u64>, icon: bool) {
    let folder = worlds_dir(data).join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("levelname.txt"), name).unwrap();
    if let Some(secs) = played {
        File::create(folder.join("level.dat"))
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }
    if icon {
        fs::write(folder.join("world_icon.jpeg"), b"jpeg").unwrap();
    }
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
    assert!(!stdout.contains("minecraftWorlds"), "{stdout}");
    assert!(!stdout.contains("com.mojang"), "{stdout}");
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

fn three_worlds(test: &str) -> PathBuf {
    let data = data_with_profiles(test);
    world(
        &data,
        "AbCdEfGhIjk=",
        "§aMy World",
        Some(1_797_843_900),
        true,
    );
    world(&data, "w2", "Older", Some(1_709_210_040), false);
    world(&data, "w3", "Fresh", None, false);
    data
}

#[test]
fn worlds_prints_one_line_per_world_newest_played_first() {
    let data = three_worlds("lines");
    assert_eq!(
        ok(&data, &["content", "worlds", "p2"]),
        "AbCdEfGhIjk=\tMy World\t2026-12-21 09:05\n\
         w2\tOlder\t2024-02-29 12:34\n\
         w3\tFresh\t-\n"
    );
}

#[test]
fn worlds_json_prints_the_four_fields() {
    let data = three_worlds("json");
    assert_eq!(
        ok(&data, &["content", "worlds", "p2", "--json"]),
        "[{\"id\":\"AbCdEfGhIjk=\",\"name\":\"My World\",\"last_played\":1797843900,\"has_icon\":true},\
         {\"id\":\"w2\",\"name\":\"Older\",\"last_played\":1709210040,\"has_icon\":false},\
         {\"id\":\"w3\",\"name\":\"Fresh\",\"last_played\":null,\"has_icon\":false}]\n"
    );
}

#[test]
fn a_profile_that_never_ran_prints_nothing() {
    let data = data_with_profiles("empty");
    assert_eq!(ok(&data, &["content", "worlds", "p1"]), "");
    assert_eq!(ok(&data, &["content", "worlds", "p1", "--json"]), "[]\n");
}

#[test]
fn an_unknown_profile_exits_non_zero_and_says_why() {
    let data = data_with_profiles("unknown");
    assert_eq!(
        fails(&data, &["content", "worlds", "p9"]),
        "bmac: no profile has the id \"p9\"\n"
    );
}

#[test]
fn a_linked_worlds_folder_exits_non_zero_without_its_path() {
    let data = data_with_profiles("linked");
    let real = data.join("real");
    fs::create_dir_all(real.join("w1")).unwrap();
    let link = worlds_dir(&data);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&real, &link).unwrap();
    let stderr = fails(&data, &["content", "worlds", "p2", "--json"]);
    assert!(stderr.contains("symbolic link"), "{stderr}");
}

/// A pack folder `id` in `p2`'s `kind_folder` holding `manifest` as its `manifest.json`, when given.
fn pack(data: &Path, kind_folder: &str, id: &str, manifest: Option<&str>) -> PathBuf {
    let folder = paths::profile_data_dir(data, "p2")
        .join("games/com.mojang")
        .join(kind_folder)
        .join(id);
    fs::create_dir_all(&folder).unwrap();
    if let Some(manifest) = manifest {
        fs::write(folder.join("manifest.json"), manifest).unwrap();
    }
    folder
}

fn three_packs(test: &str) -> PathBuf {
    let data = data_with_profiles(test);
    let leaves = pack(
        &data,
        "resource_packs",
        "leaves",
        Some(r#"{"header": {"name": "pack.name", "uuid": "r-uuid", "version": [1, 2, 0]}}"#),
    );
    fs::create_dir(leaves.join("texts")).unwrap();
    fs::write(
        leaves.join("texts/en_US.lang"),
        "pack.name=Better Leaves\t#\tname\n",
    )
    .unwrap();
    fs::write(leaves.join("pack_icon.png"), b"png").unwrap();
    pack(
        &data,
        "behavior_packs",
        "mobs",
        Some(
            "// by hand\n{\"header\": {\"name\": \"\u{a7}cAngry Mobs\", \"uuid\": \"b-uuid\", \"version\": \"0.3.1\"}}",
        ),
    );
    pack(&data, "behavior_packs", "zz-unnamed", None);
    data
}

#[test]
fn packs_prints_one_line_per_pack_by_name() {
    let data = three_packs("packs-lines");
    assert_eq!(
        ok(&data, &["content", "packs", "p2"]),
        "behavior_pack\tmobs\tAngry Mobs\t0.3.1\n\
         resource_pack\tleaves\tBetter Leaves\t1.2.0\n\
         behavior_pack\tzz-unnamed\tzz-unnamed\t-\n"
    );
}

#[test]
fn packs_json_prints_the_six_fields() {
    let data = three_packs("packs-json");
    assert_eq!(
        ok(&data, &["content", "packs", "p2", "--json"]),
        "[{\"kind\":\"behavior_pack\",\"id\":\"mobs\",\"name\":\"Angry Mobs\",\"uuid\":\"b-uuid\",\
         \"version\":\"0.3.1\",\"has_icon\":false},\
         {\"kind\":\"resource_pack\",\"id\":\"leaves\",\"name\":\"Better Leaves\",\"uuid\":\"r-uuid\",\
         \"version\":\"1.2.0\",\"has_icon\":true},\
         {\"kind\":\"behavior_pack\",\"id\":\"zz-unnamed\",\"name\":\"zz-unnamed\",\"uuid\":null,\
         \"version\":null,\"has_icon\":false}]\n"
    );
}

#[test]
fn a_profile_that_never_ran_prints_no_packs() {
    let data = data_with_profiles("packs-empty");
    assert_eq!(ok(&data, &["content", "packs", "p1"]), "");
    assert_eq!(ok(&data, &["content", "packs", "p1", "--json"]), "[]\n");
}

#[test]
fn packs_of_an_unknown_profile_exits_non_zero_and_says_why() {
    let data = data_with_profiles("packs-unknown");
    assert_eq!(
        fails(&data, &["content", "packs", "p9", "--json"]),
        "bmac: no profile has the id \"p9\"\n"
    );
}

#[test]
fn a_linked_packs_folder_exits_non_zero_without_its_path() {
    let data = data_with_profiles("packs-linked");
    let real = data.join("real");
    fs::create_dir_all(real.join("p1")).unwrap();
    let link = paths::profile_data_dir(&data, "p2").join("games/com.mojang/behavior_packs");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&real, &link).unwrap();
    let stderr = fails(&data, &["content", "packs", "p2"]);
    assert_eq!(
        stderr,
        "bmac: the behavior_packs folder in the profile's game data is a symbolic link; bmac does not follow it\n"
    );
}
