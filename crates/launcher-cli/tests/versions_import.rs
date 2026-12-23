//! Runs `bmac versions import` with `BMAC_DATA_DIR` pointing at a temp folder and made-up version folders.
//!
//! Debug builds only: a release binary ignores the data folder override and would import into the real folder.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::{GAME_LIBRARY, GAME_PACKAGES};
use launcher_core::apk::fixture::{Encoding, Manifest, PACKAGE, Value};
use launcher_core::paths;

/// A test's folder, removed when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Scratch {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("bmac-cli-import-{}-{test}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    /// A made-up version folder whose name says nothing of its version.
    fn game(&self, name: &str, package: &str, version: &str) -> PathBuf {
        let folder = self.0.join(name);
        let manifest = Manifest::base(Encoding::Utf8)
            .with("package", false, Value::Str(package.to_owned()))
            .with("versionName", true, Value::Str(version.to_owned()));
        write(&folder.join(MANIFEST_ENTRY), &manifest.to_axml());
        write(&folder.join(GAME_LIBRARY), b"game");
        write(&folder.join("assets/a.json"), b"{}");
        folder
    }

    fn bmac(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bmac"))
            .args(args)
            .current_dir(&self.0)
            .env(paths::DATA_DIR_ENV, self.0.join("data"))
            .output()
            .expect("run bmac")
    }

    fn installed(&self) -> String {
        let output = self.bmac(&["versions", "installed"]);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn assert_refused(&self, folder: &str, reason: &str) {
        let output = self.bmac(&["versions", "import", folder]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!("bmac: {reason}\n")
        );
    }
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn versions_import_prints_the_manifests_version_and_installs_it_once() {
    let s = Scratch::new("installs");
    let folder = s.game("1.0 (old)", GAME_PACKAGES[0], "1.26.71.1");
    write(&folder.join("notes.txt"), b"mine");
    assert_eq!(s.installed(), "");

    let output = s.bmac(&["versions", "import", "1.0 (old)"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1.26.71.1\n");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(s.installed(), "1.26.71.1\n");
    let copy = s.0.join("data/versions/1.26.71.1");
    assert_eq!(fs::read(copy.join("assets/a.json")).unwrap(), b"{}");
    assert!(!copy.join("notes.txt").exists());
    assert!(folder.join("notes.txt").exists() && folder.join(GAME_LIBRARY).exists());

    s.assert_refused("1.0 (old)", "game version 1.26.71.1 is already installed");
    assert_eq!(s.installed(), "1.26.71.1\n");
}

#[test]
fn versions_import_refuses_what_is_no_game_version_and_installs_nothing() {
    let s = Scratch::new("refuses");
    s.game("other", PACKAGE, "1.0");
    s.assert_refused(
        "other",
        "not a game version bmac can import: its package org.example.bmacfixture is not Minecraft \
         (com.mojang.minecraftpe, com.mojang.minecrafttrialpe, com.mojang.minecraftedu)",
    );
    let no_library = s.game("no library", GAME_PACKAGES[0], "1.0");
    fs::remove_file(no_library.join(GAME_LIBRARY)).unwrap();
    s.assert_refused(
        "no library",
        "not a game version bmac can import: it has no lib/arm64-v8a/libminecraftpe.so",
    );
    let linked = s.game("linked", GAME_PACKAGES[0], "1.0");
    std::os::unix::fs::symlink("/etc/hosts", linked.join("assets/hosts")).unwrap();
    s.assert_refused(
        "linked",
        "\"assets/hosts\" is a symbolic link; bmac imports only real files and folders",
    );
    assert_eq!(s.installed(), "");
    assert!(!s.0.join("data").exists());
}
