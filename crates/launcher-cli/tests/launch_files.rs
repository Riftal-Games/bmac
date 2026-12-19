//! Runs `bmac launch-files fetch` against a mock server serving synthetic zips shaped like the PlayFab and
//! `mvk-angle.zip` archives, a plain file standing in for the compatibility mod, and a mock Google Play whose
//! 1.26.0.2 arm64 split holds a fixture libmaesdk.so. `BMAC_DATA_DIR` is a temp folder, `BMAC_LAUNCH_SOURCES` a table
//! pointing at the mock, `BMAC_LAUNCH_HASHES` the fixture files' hashes, and the token store the in-memory one,
//! seeded with fake values or left empty. No real PlayFab, graphics, mod or game file is used, and no Keychain.
//!
//! Tests that fetch no substitute put a fixture libmaesdk.so in place first, so Google is never asked.
//!
//! Debug builds only: a release binary ignores these overrides and would fetch the real archive.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

use launcher_core::apk::fixture::{Entry, zip_entries};
use launcher_core::launch::{self, LAUNCH_FILES_DIR};
use launcher_core::launch_files::SOURCES_ENV;
use launcher_core::paths;
use mockito::{Matcher, Server, ServerGuard};

const PLAYFAB: &str = "mods/patches/libPlayFabMultiplayer.so";
const SUBSTITUTE: &str = "substitutes/1.26.0.2/libmaesdk.so";
/// Stands in for 1.26.0.2's libmaesdk.so in tests that fetch no substitute. Not a real library.
const SUBSTITUTE_BYTES: &[u8] = b"a fixture libmaesdk.so";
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
        let substitute = dir.join("data").join(LAUNCH_FILES_DIR).join(SUBSTITUTE);
        fs::create_dir_all(substitute.parent().unwrap()).unwrap();
        fs::write(&substitute, SUBSTITUTE_BYTES).unwrap();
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

    fn substitute(&self) -> PathBuf {
        self.data().join(LAUNCH_FILES_DIR).join(SUBSTITUTE)
    }

    /// The recipe hash file: `lines`, then the substitute's line expecting `substitute`.
    fn write_hashes(&self, lines: &str, substitute: &[u8]) {
        let copy = self.scratch.0.join("substitute");
        fs::write(&copy, substitute).unwrap();
        fs::write(
            self.scratch.0.join("hashes"),
            format!("{lines}{}  launch-files/{SUBSTITUTE}\n", sha256(&copy)),
        )
        .unwrap();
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
        self.write_hashes(
            &format!("{}  launch-files/{PLAYFAB}\n", sha256(&library)),
            SUBSTITUTE_BYTES,
        );
    }

    /// Signed out, with Google at an address that refuses connections.
    fn bmac(&self) -> Output {
        self.command().output().unwrap()
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bmac"));
        command
            .args(["launch-files", "fetch"])
            .env(paths::DATA_DIR_ENV, self.data())
            .env(SOURCES_ENV, self.scratch.0.join("sources.json"))
            .env(launch::LAUNCH_HASHES_ENV, self.scratch.0.join("hashes"))
            .env("BMAC_TOKEN_STORE", "memory")
            .env_remove("BMAC_TOKEN_STORE_SEED")
            .env("BMAC_GOOGLE_BASE_URL", "http://127.0.0.1:9");
        command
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
    setup.write_hashes(&hashes, SUBSTITUTE_BYTES);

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
        self.write_hashes(
            &format!("{}  launch-files/{MOD}\n", sha256(&expected_copy)),
            SUBSTITUTE_BYTES,
        );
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

const DELIVERY: &str = "/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc=972600002&fdcf=1&fdcf=2";
const COOKIE: &str = "fake-download-cookie-for-tests";
const SEED: &str = "account_token=fake-account-token-for-tests\nemail=player@example.test\n\
                    android_id=feedfacecafebeef\ncheckin_consistency_token=fake-consistency-for-tests\n";

fn varint(mut value: usize, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn field(tag: usize, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(tag << 3 | 2, &mut out);
    varint(value.len(), &mut out);
    out.extend_from_slice(value);
    out
}

fn int(tag: usize, value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    varint(tag << 3, &mut out);
    varint(value, &mut out);
    out
}

/// `deliveryResponse` [21] offering a base and the arm64 split of `split_size` bytes, with a download cookie.
fn offered(url: &str, split_size: usize) -> Vec<u8> {
    let split = [
        field(1, b"config.arm64_v8a"),
        int(2, split_size),
        field(5, format!("{url}/apk/split").as_bytes()),
    ]
    .concat();
    let data = [
        int(1, 30_000_000),
        field(3, format!("{url}/apk/base").as_bytes()),
        field(
            5,
            &[field(1, b"Fake"), field(2, COOKIE.as_bytes())].concat(),
        ),
        field(15, &split),
    ]
    .concat();
    field(1, &field(21, &field(2, &data)))
}

fn asked(request: &mockito::Request) -> (usize, usize) {
    let value = request.header("range")[0].to_str().unwrap().to_owned();
    let (start, last) = value
        .strip_prefix("bytes=")
        .and_then(|span| span.split_once('-'))
        .unwrap();
    (start.parse().unwrap(), last.parse().unwrap())
}

/// Google Play with no terms asked, offering 1.26.0.2 with an arm64 split that holds `library`, served by ranges
/// only. Returns the mocks that must see no request: an unranged split request, the base APK and `acceptTos`.
fn serve_play(server: &mut ServerGuard, library: &[u8]) -> [mockito::Mock; 3] {
    let split = Arc::new(zip_entries(&[
        Entry::File("AndroidManifest.xml", b"not a real manifest"),
        Entry::Dir("lib/"),
        Entry::Dir("lib/arm64-v8a/"),
        Entry::File("lib/arm64-v8a/libother.so", &[3u8; 400_000]),
        Entry::File("lib/arm64-v8a/libmaesdk.so", library),
    ]));
    let url = server.url();
    server
        .mock("POST", "/auth")
        .with_body("Auth=fake-auth-for-tests\n")
        .create();
    server.mock("GET", "/fdfe/userSettings").create();
    server
        .mock("GET", "/fdfe/toc")
        .with_body(field(1, &field(6, &[])))
        .create();
    server
        .mock("GET", DELIVERY)
        .with_body(offered(&url, split.len()))
        .expect(1)
        .create();
    let body = Arc::clone(&split);
    server
        .mock("GET", "/apk/split")
        .match_header("range", Matcher::Regex(r"^bytes=\d+-\d+$".into()))
        .match_header("cookie", format!("Fake={COOKIE}").as_str())
        .with_status(206)
        .expect_at_least(1)
        .with_header_from_request("content-range", move |request| {
            let (start, last) = asked(request);
            format!("bytes {start}-{last}/{}", split.len())
        })
        .with_body_from_request(move |request| {
            let (start, last) = asked(request);
            body[start..=last].to_vec()
        })
        .create();
    [
        server
            .mock("GET", Matcher::Any)
            .match_header("range", Matcher::Missing)
            .expect(0)
            .create(),
        server.mock("GET", "/apk/base").expect(0).create(),
        server
            .mock("POST", Matcher::Regex("acceptTos".into()))
            .expect(0)
            .create(),
    ]
}

/// A fixture libmaesdk.so; the substitute's hash line expects it.
fn fixture_libmaesdk() -> Vec<u8> {
    (0..300_000u32).map(|i| (i % 239) as u8).collect()
}

fn assert_prints_no_secret(output: &Output) {
    let all = format!("{}{}", text(&output.stdout), text(&output.stderr));
    for secret in [
        "http",
        "127.0.0.1",
        "/apk/",
        COOKIE,
        "Fake=",
        "fake-",
        "feedface",
        "example.test",
    ] {
        assert!(!all.contains(secret), "{secret:?} printed: {all}");
    }
}

#[test]
fn signed_in_fetch_places_the_public_files_then_libmaesdk_from_the_split() {
    let setup = Setup::new("substitute");
    fs::remove_file(setup.substitute()).unwrap();
    let libmaesdk = fixture_libmaesdk();
    let archive = setup.scratch.0.join("archive");
    fs::write(&archive, &setup.zip).unwrap();
    let mut server = Server::new();
    server
        .mock("GET", "/playfab.zip")
        .with_body(&setup.zip)
        .expect(1)
        .create();
    let untouched = serve_play(&mut server, &libmaesdk);
    setup.write_overrides(&format!("{}/playfab.zip", server.url()), &sha256(&archive));
    let playfab = sha256(&setup.scratch.0.join("library"));
    setup.write_hashes(&format!("{playfab}  launch-files/{PLAYFAB}\n"), &libmaesdk);
    let seed = setup.scratch.0.join("seed");
    fs::write(&seed, SEED).unwrap();

    let output = setup
        .command()
        .env("BMAC_TOKEN_STORE_SEED", &seed)
        .env("BMAC_GOOGLE_BASE_URL", server.url())
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");
    assert_eq!(text(&output.stdout).lines().last(), Some("ready"));
    assert_prints_no_secret(&output);
    assert_eq!(fs::read(setup.placed()).unwrap(), setup.library);
    assert_eq!(fs::read(setup.substitute()).unwrap(), libmaesdk);
    assert!(!setup.data().join("versions").exists());
    assert_eq!(
        fs::read_dir(setup.substitute().parent().unwrap())
            .unwrap()
            .count(),
        1
    );
    for mock in untouched {
        mock.assert();
    }

    let again = setup
        .command()
        .env("BMAC_TOKEN_STORE_SEED", &seed)
        .env("BMAC_GOOGLE_BASE_URL", server.url())
        .output()
        .unwrap();
    assert!(again.status.success(), "{again:?}");
    assert_eq!(text(&again.stdout), "ready\n");
}

#[test]
fn signed_out_fetch_places_the_public_files_then_asks_for_a_sign_in_and_exits_1() {
    let setup = Setup::new("signed-out");
    fs::remove_file(setup.substitute()).unwrap();
    let archive = setup.scratch.0.join("archive");
    fs::write(&archive, &setup.zip).unwrap();
    let mut server = Server::new();
    server
        .mock("GET", "/playfab.zip")
        .with_body(&setup.zip)
        .expect(1)
        .create();
    let google = [
        server
            .mock("GET", Matcher::Regex("^/(fdfe|apk)/".into()))
            .expect(0)
            .create(),
        server.mock("POST", Matcher::Any).expect(0).create(),
    ];
    setup.write_overrides(&format!("{}/playfab.zip", server.url()), &sha256(&archive));

    let output = setup
        .command()
        .env("BMAC_GOOGLE_BASE_URL", server.url())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(
        text(&output.stderr),
        "bmac: a Google sign-in is needed for the rest of the launch files: libmaesdk from 1.26.0.2 \
         (libmaesdk.so)\n"
    );
    assert!(!text(&output.stdout).contains("ready"), "{output:?}");
    assert_prints_no_secret(&output);
    assert_eq!(fs::read(setup.placed()).unwrap(), setup.library);
    assert!(!setup.substitute().exists());
    for mock in google {
        mock.assert();
    }
}
