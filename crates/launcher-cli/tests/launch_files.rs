//! Runs `bmac launch-files fetch` against a mock server serving synthetic zips shaped like the PlayFab and
//! `mvk-angle.zip` archives and a plain file standing in for the compatibility mod, with `BMAC_DATA_DIR` at a temp folder, `BMAC_LAUNCH_SOURCES` at a table pointing at the
//! mock, and `BMAC_LAUNCH_HASHES` at the fixture files' hashes. No real PlayFab, graphics or mod file is used.
//!
//! Debug builds only: a release binary ignores these overrides and would fetch the real archive.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use launcher_core::apk::fixture::{Entry, zip_entries};
use launcher_core::launch::{self, LAUNCH_FILES_DIR};
use launcher_core::launch_files::SOURCES_ENV;
use launcher_core::paths;
use mockito::{Matcher, Server};

const PLAYFAB: &str = "mods/patches/libPlayFabMultiplayer.so";
const ENTRY: &str = "bin/arm64-v8a/libPlayFabMultiplayer.so";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Setup {
    scratch: Scratch,
    library: Vec<u8>,
    zip: Vec<u8>,
}

impl Setup {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "bmac-cli-launch-files-{}-{test}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("data")).unwrap();
        let library: Vec<u8> = (0..150_000u32).map(|i| (i % 233) as u8).collect();
        let zip = zip_entries(&[
            Entry::Dir("bin/"),
            Entry::Dir("bin/arm64-v8a/"),
            Entry::File(ENTRY, &library),
            Entry::File("bin/x86_64/libPlayFabMultiplayer.so", b"the other abi"),
        ]);
        Self {
            scratch: Scratch(dir),
            library,
            zip,
        }
    }

    fn data(&self) -> PathBuf {
        self.scratch.0.join("data")
    }

    fn placed(&self) -> PathBuf {
        self.data().join(LAUNCH_FILES_DIR).join(PLAYFAB)
    }

    /// The sources table and the recipe hash file, the table naming `archive_sha256` for the zip.
    fn write_overrides(&self, url: &str, archive_sha256: &str) {
        let table = format!(
            r#"[{{"name":"playfab.zip","url":"{url}","size":{},"sha256":"{archive_sha256}","entries":[{{"entry":"{ENTRY}","file":"{PLAYFAB}"}}]}}]"#,
            self.zip.len()
        );
        fs::write(self.scratch.0.join("sources.json"), table).unwrap();
        let library = self.scratch.0.join("library");
        fs::write(&library, &self.library).unwrap();
        fs::write(
            self.scratch.0.join("hashes"),
            format!("{}  launch-files/{PLAYFAB}\n", sha256(&library)),
        )
        .unwrap();
    }

    fn bmac(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bmac"))
            .args(["launch-files", "fetch"])
            .env(paths::DATA_DIR_ENV, self.data())
            .env(SOURCES_ENV, self.scratch.0.join("sources.json"))
            .env(launch::LAUNCH_HASHES_ENV, self.scratch.0.join("hashes"))
            .output()
            .unwrap()
    }
}

fn sha256(path: &Path) -> String {
    let output = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .expect("run shasum");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()[..64].to_owned()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn fetch_places_playfab_prints_progress_then_ready_and_skips_it_next_time() {
    let setup = Setup::new("success");
    let archive = setup.scratch.0.join("archive");
    fs::write(&archive, &setup.zip).unwrap();
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/playfab.zip")
        .with_body(&setup.zip)
        .expect(1)
        .create();
    setup.write_overrides(&format!("{}/playfab.zip", server.url()), &sha256(&archive));

    let output = setup.bmac();
    let stdout = text(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.last(), Some(&"ready"), "{stdout}");
    assert!(lines.contains(&"playfab.zip: 100% of 0.0 MB"), "{stdout}");
    assert_eq!(fs::read(setup.placed()).unwrap(), setup.library);
    assert_eq!(
        fs::read_dir(setup.data().join("downloads/.launch-files"))
            .unwrap()
            .count(),
        0
    );

    let again = setup.bmac();
    assert!(again.status.success(), "{again:?}");
    assert_eq!(text(&again.stdout), "ready\n");
    mock.assert();
}

#[test]
fn a_wrong_archive_prints_the_error_without_the_url_and_exits_1() {
    let setup = Setup::new("wrong-archive");
    let mut server = Server::new();
    server
        .mock("GET", "/playfab.zip")
        .match_query(Matcher::Any)
        .with_body(&setup.zip)
        .create();
    let url = format!("{}/playfab.zip?token=s3cr3t", server.url());
    setup.write_overrides(&url, &"0".repeat(64));

    let output = setup.bmac();
    let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        stderr,
        "bmac: playfab.zip: hash check failed: the file is not the expected one\n"
    );
    assert!(!stdout.contains("ready"), "{stdout}");
    for leak in ["127.0.0.1", "s3cr3t", "http"] {
        assert!(!stdout.contains(leak) && !stderr.contains(leak), "{leak}");
    }
    assert!(!setup.placed().exists());
}

const GRAPHICS: [&str; 4] = [
    "mvk-angle/libEGL.dylib",
    "mvk-angle/libGLESv2.dylib",
    "mvk-angle/libMoltenVK.dylib",
    "mvk-angle/MoltenVK_icd.json",
];

#[test]
fn fetch_places_the_graphics_folder_and_sends_no_request_once_it_is_valid() {
    let setup = Setup::new("graphics");
    let files: Vec<Vec<u8>> = (0..GRAPHICS.len())
        .map(|i| {
            (0..20_000 + i * 7)
                .map(|b| ((b * (i + 5)) % 239) as u8)
                .collect()
        })
        .collect();
    let mut entries = vec![Entry::Dir("mvk-angle/")];
    for (file, bytes) in GRAPHICS.iter().zip(&files) {
        entries.push(Entry::File(file, bytes));
    }
    entries.push(Entry::File(
        "__MACOSX/mvk-angle/._libMoltenVK.dylib",
        b"AppleDouble",
    ));
    let zip = zip_entries(&entries);
    let archive = setup.scratch.0.join("archive");
    fs::write(&archive, &zip).unwrap();
    let table_entries: Vec<String> = GRAPHICS
        .iter()
        .map(|file| format!(r#"{{"entry":"{file}","file":"{file}"}}"#))
        .collect();
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/mvk-angle.zip")
        .with_body(&zip)
        .expect(1)
        .create();
    let table = format!(
        r#"[{{"name":"mvk-angle.zip","url":"{}/mvk-angle.zip","size":{},"sha256":"{}","folder":"mvk-angle","entries":[{}]}}]"#,
        server.url(),
        zip.len(),
        sha256(&archive),
        table_entries.join(",")
    );
    fs::write(setup.scratch.0.join("sources.json"), table).unwrap();
    let mut hashes = String::new();
    for (i, (file, bytes)) in GRAPHICS.iter().zip(&files).enumerate() {
        let copy = setup.scratch.0.join(format!("graphics-{i}"));
        fs::write(&copy, bytes).unwrap();
        hashes.push_str(&format!("{}  launch-files/{file}\n", sha256(&copy)));
    }
    fs::write(setup.scratch.0.join("hashes"), hashes).unwrap();

    let output = setup.bmac();
    let stdout = text(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout.lines().last(), Some("ready"), "{stdout}");
    let folder = setup.data().join(LAUNCH_FILES_DIR).join("mvk-angle");
    let mut names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "MoltenVK_icd.json",
            "libEGL.dylib",
            "libGLESv2.dylib",
            "libMoltenVK.dylib"
        ]
    );
    for (file, bytes) in GRAPHICS.iter().zip(&files) {
        assert_eq!(
            &fs::read(setup.data().join(LAUNCH_FILES_DIR).join(file)).unwrap(),
            bytes
        );
    }

    let again = setup.bmac();
    assert!(again.status.success(), "{again:?}");
    assert_eq!(text(&again.stdout), "ready\n");
    mock.assert();
}

const MOD: &str = "mods/libmcpelauncher-updates.so";

impl Setup {
    /// A table with one plain file, the mod, served at `url`, and a hash file expecting `expected` of it.
    fn write_mod_overrides(&self, url: &str, asset: &[u8], expected: &[u8]) {
        let asset_copy = self.scratch.0.join("asset");
        fs::write(&asset_copy, asset).unwrap();
        let table = format!(
            r#"[{{"name":"mod.so","url":"{url}","size":{},"sha256":"{}","file":"{MOD}"}}]"#,
            asset.len(),
            sha256(&asset_copy)
        );
        fs::write(self.scratch.0.join("sources.json"), table).unwrap();
        let expected_copy = self.scratch.0.join("expected");
        fs::write(&expected_copy, expected).unwrap();
        fs::write(
            self.scratch.0.join("hashes"),
            format!("{}  launch-files/{MOD}\n", sha256(&expected_copy)),
        )
        .unwrap();
    }

    fn mod_placed(&self) -> PathBuf {
        self.data().join(LAUNCH_FILES_DIR).join(MOD)
    }
}

#[test]
fn fetch_places_the_mod_as_a_plain_file_in_place_of_another_build() {
    let setup = Setup::new("mod");
    let library: Vec<u8> = (0..120_000u32).map(|i| (i % 227) as u8).collect();
    fs::create_dir_all(setup.mod_placed().parent().unwrap()).unwrap();
    fs::write(setup.mod_placed(), b"S-11's build").unwrap();
    let mut server = Server::new();
    let mock = server
        .mock("GET", "/mod.so")
        .with_body(&library)
        .expect(1)
        .create();
    setup.write_mod_overrides(&format!("{}/mod.so", server.url()), &library, &library);

    let output = setup.bmac();
    let stdout = text(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout.lines().last(), Some("ready"), "{stdout}");
    assert!(stdout.contains("mod.so: 100% of 0.1 MB"), "{stdout}");
    assert_eq!(fs::read(setup.mod_placed()).unwrap(), library);
    assert_eq!(
        fs::read_dir(setup.data().join("downloads/.launch-files"))
            .unwrap()
            .count(),
        0
    );

    let again = setup.bmac();
    assert!(again.status.success(), "{again:?}");
    assert_eq!(text(&again.stdout), "ready\n");
    mock.assert();
}

#[test]
fn a_mod_asset_the_recipe_does_not_expect_keeps_the_old_one_and_exits_1() {
    let setup = Setup::new("mod-wrong");
    let library: Vec<u8> = (0..120_000u32).map(|i| (i % 227) as u8).collect();
    fs::create_dir_all(setup.mod_placed().parent().unwrap()).unwrap();
    fs::write(setup.mod_placed(), b"S-11's build").unwrap();
    let mut server = Server::new();
    server.mock("GET", "/mod.so").with_body(&library).create();
    setup.write_mod_overrides(
        &format!("{}/mod.so", server.url()),
        &library,
        b"the release build",
    );

    let output = setup.bmac();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        text(&output.stderr),
        "bmac: a fetched launch file is not the expected build: compatibility mod \
         (libmcpelauncher-updates.so)\n"
    );
    assert!(!text(&output.stdout).contains("ready"));
    assert_eq!(fs::read(setup.mod_placed()).unwrap(), b"S-11's build");
}
