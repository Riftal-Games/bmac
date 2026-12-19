//! Runs `bmac versions download` against one mock server that serves the versiondb list, Google and synthetic
//! APKs built here by `apk::fixture`, with the in-memory store seeded with fake values and a temp data folder. No
//! real game file is used.
//!
//! Debug builds only: a release binary ignores the store, endpoint and data folder overrides.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::apk::fixture::{Encoding, Entry, Manifest, Value, zip_entries};
use mockito::{Matcher, ServerGuard};

const NAME: &str = "1.21.72.01";
const CODE: u32 = 972107201;
const LIST: &str = r#"[[972107201,"1.21.72.01",0]]"#;
const DELIVERY: &str = "/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc=972107201&fdcf=1&fdcf=2";
const COOKIE: &str = "fake-download-cookie-for-tests";
const SEED: &str = "account_token=fake-account-token-for-tests\nemail=player@example.test\n\
                    android_id=feedfacecafebeef\ncheckin_consistency_token=fake-consistency-for-tests\n";
const FILES: [&str; 2] = ["base.apk", "split_config.arm64_v8a.apk"];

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

fn game_manifest(split: Option<&str>) -> Vec<u8> {
    let manifest = match split {
        None => Manifest::base(Encoding::Utf16).with("versionName", true, Value::Str(NAME.into())),
        Some(split) => Manifest::split(Encoding::Utf8, split),
    };
    manifest
        .with(
            "package",
            false,
            Value::Str("com.mojang.minecraftpe".into()),
        )
        .with("versionCode", true, Value::Int(CODE))
        .to_axml()
}

/// The base APK with one asset, and the arm64 split with the game library, written under `dir` and read back,
/// so the server sends what is on disk.
fn game_apks(dir: &Path) -> [Vec<u8>; 2] {
    let (base, split) = (game_manifest(None), game_manifest(Some("config.arm64_v8a")));
    let apks = [
        zip_entries(&[
            Entry::File("AndroidManifest.xml", &base),
            Entry::File("assets/fake.txt", b"a fake asset"),
        ]),
        zip_entries(&[
            Entry::File("AndroidManifest.xml", &split),
            Entry::File(GAME_LIBRARY, b"not a real library"),
        ]),
    ];
    fs::create_dir_all(dir).unwrap();
    ["base.apk", "split.apk"]
        .into_iter()
        .zip(apks)
        .map(|(name, apk)| {
            fs::write(dir.join(name), apk).unwrap();
            fs::read(dir.join(name)).unwrap()
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

/// `deliveryResponse` [21] for the two fixture APKs, with no hash fields, so only sizes can be checked.
fn offered(url: &str, sizes: [usize; 2]) -> Vec<u8> {
    let split = [
        field(1, b"config.arm64_v8a"),
        int(2, sizes[1]),
        field(5, format!("{url}/apk/split").as_bytes()),
    ]
    .concat();
    let data = [
        int(1, sizes[0]),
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

/// Serves the two fixture APKs and returns their total size.
fn serve(server: &mut ServerGuard, apks: &Path) -> usize {
    let apks = game_apks(apks);
    let total = apks[0].len() + apks[1].len();
    let url = server.url();
    server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_body(LIST)
        .create();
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
        .with_body(offered(&url, [apks[0].len(), apks[1].len()]))
        .create();
    for (path, apk) in ["/apk/base", "/apk/split"].iter().zip(apks) {
        server
            .mock("GET", *path)
            .match_header("cookie", format!("Fake={COOKIE}").as_str())
            .with_body(apk)
            .create();
    }
    server
        .mock("POST", Matcher::Regex("acceptTos".into()))
        .expect(0)
        .create();
    total
}

fn bmac(server: &ServerGuard, data: &Path, name: &str) -> Output {
    let seed = data.with_extension("seed");
    fs::write(&seed, SEED).unwrap();
    Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(["versions", "download", name])
        .env("BMAC_TOKEN_STORE", "memory")
        .env("BMAC_TOKEN_STORE_SEED", &seed)
        .env("BMAC_GOOGLE_BASE_URL", server.url())
        .env("BMAC_VERSIONDB_URL", server.url())
        .env("BMAC_DATA_DIR", data)
        .output()
        .expect("run bmac")
}

fn scratch(test: &str) -> PathBuf {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("download_{test}"));
    if data.exists() {
        fs::remove_dir_all(&data).unwrap();
    }
    data
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn download_prints_progress_per_file_then_the_folder_and_never_a_url() {
    let mut server = mockito::Server::new();
    let data = scratch("full");
    let total = serve(&mut server, &data.with_extension("apks"));

    let output = bmac(&server, &data, "1.21.72.01");

    let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
    assert!(output.status.success(), "{stdout}{stderr}");
    let all = format!("{stdout}{stderr}");
    for secret in ["http", COOKIE, "Fake=", "fake-", "feedface", "example.test"] {
        assert!(!all.contains(secret), "{secret:?} printed: {all}");
    }
    let lines: Vec<&str> = stdout.lines().collect();
    let planned = format!("2 files, {:.1} MB", total as f64 / 1_000_000.0);
    assert_eq!(lines.first().copied(), Some(planned.as_str()), "{stdout}");
    assert_eq!(
        lines.iter().filter(|line| **line == planned).count(),
        1,
        "{stdout}"
    );
    let version = data.join("versions/1.21.72.01");
    assert_eq!(lines.last().copied(), Some(version.to_str().unwrap()));
    assert!(version.join("lib/arm64-v8a/libminecraftpe.so").is_file());
    assert!(!data.join("downloads/1.21.72.01").exists());
    for file in FILES {
        let of_file = |what: &str| {
            lines
                .iter()
                .filter(|line| line.starts_with(&format!("{file}: ")) && line.contains(what))
                .count()
        };
        assert_eq!(of_file("% of "), 1, "{stdout}");
        assert_eq!(of_file("size check only"), 1, "{stdout}");
    }
}

#[test]
fn download_refuses_an_installed_version_and_leaves_it_alone() {
    let mut server = mockito::Server::new();
    let data = scratch("installed");
    serve(&mut server, &data.with_extension("apks"));
    let version = data.join("versions/1.21.72.01");
    let kept = version.join("kept.txt");
    fs::create_dir_all(version.join(GAME_LIBRARY).parent().unwrap()).unwrap();
    fs::write(version.join(GAME_LIBRARY), "").unwrap();
    fs::write(version.join("AndroidManifest.xml"), "").unwrap();
    fs::write(&kept, "kept").unwrap();

    let output = bmac(&server, &data, "1.21.72.01");

    assert!(!output.status.success(), "{output:?}");
    assert_eq!(
        text(&output.stderr),
        "bmac: game version 1.21.72.01 is already installed\n"
    );
    assert_eq!(fs::read_to_string(&kept).unwrap(), "kept");
}

#[test]
fn download_refuses_a_name_not_in_the_version_list_and_asks_google_nothing() {
    let mut server = mockito::Server::new();
    let data = scratch("unknown");
    server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_body(LIST)
        .create();
    let google = [
        server
            .mock("GET", Matcher::Regex("^/(fdfe|apk)/".into()))
            .expect(0)
            .create(),
        server.mock("POST", Matcher::Any).expect(0).create(),
    ];

    let output = bmac(&server, &data, "1.21.72");

    assert!(!output.status.success(), "{output:?}");
    assert_eq!(text(&output.stdout), "");
    assert_eq!(
        text(&output.stderr),
        "bmac: \"1.21.72\" is not in the version list; \"bmac versions remote --all\" lists them\n"
    );
    for mock in google {
        mock.assert();
    }
    assert!(!data.exists());
}
