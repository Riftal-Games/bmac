//! Runs `bmac profiles ...` with `BMAC_DATA_DIR` pointing at a temp folder.
//!
//! Debug builds only: a release binary ignores the data folder override and would read the real folder.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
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
