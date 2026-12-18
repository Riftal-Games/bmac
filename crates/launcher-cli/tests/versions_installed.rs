//! Runs `bmac versions installed` with `BMAC_DATA_DIR` pointing at a temp folder.
//!
//! Debug builds only: a release binary ignores the data folder override and would read the real folder.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::paths;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-cli-installed-{}", std::process::id()))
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

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn versions_installed_prints_one_name_per_line_newest_first() {
    let data = scratch("lines");
    install(&data, "1.21.9.0");
    install(&data, "1.21.72.01");
    install(&data, "1.21.100.1");
    fs::create_dir_all(paths::versions_dir(&data).join("1.21.80.3")).unwrap();
    let output = bmac(&data, &["versions", "installed"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output), "1.21.100.1\n1.21.72.01\n1.21.9.0\n");
}

#[test]
fn versions_installed_json_prints_names_only() {
    let data = scratch("json");
    install(&data, "1.21.72.01");
    let output = bmac(&data, &["versions", "installed", "--json"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output), "[{\"name\":\"1.21.72.01\"}]\n");
}

#[test]
fn versions_installed_with_nothing_installed_prints_nothing() {
    let data = scratch("empty");
    let output = bmac(&data, &["versions", "installed"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output), "");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn versions_installed_json_with_nothing_installed_prints_an_empty_array() {
    let data = scratch("empty-json");
    let output = bmac(&data, &["versions", "installed", "--json"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output), "[]\n");
}

#[test]
fn versions_installed_fails_on_a_relative_data_folder() {
    let output = bmac(Path::new("relative-data"), &["versions", "installed"]);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(stdout(&output), "");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("must be an absolute path"), "{stderr}");
}
