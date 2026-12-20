//! Runs `bmac versions download` against one mock server that serves the versiondb list, Google and synthetic
//! APKs built here by `apk::fixture`, with the in-memory store seeded with fake values and a temp data folder. For
//! the version with a launch recipe it also serves fixture launch files, named by `BMAC_LAUNCH_SOURCES` and expected
//! by `BMAC_LAUNCH_HASHES`. No real game file or launch file is used.
//!
//! Debug builds only: a release binary ignores the store, endpoint and data folder overrides.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::apk::fixture::{Encoding, Entry, Manifest, Value, zip_entries};
use launcher_core::launch::{self, REQUIRED_LAUNCH_FILES};
use launcher_core::launch_files::SOURCES_ENV;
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

fn game_manifest(split: Option<&str>, name: &str, code: u32) -> Vec<u8> {
    let manifest = match split {
        None => Manifest::base(Encoding::Utf16).with("versionName", true, Value::Str(name.into())),
        Some(split) => Manifest::split(Encoding::Utf8, split),
    };
    manifest
        .with(
            "package",
            false,
            Value::Str("com.mojang.minecraftpe".into()),
        )
        .with("versionCode", true, Value::Int(code))
        .to_axml()
}

/// The base APK with one asset, and the arm64 split with the game library, written under `dir` and read back,
/// so the server sends what is on disk.
fn game_apks(dir: &Path, name: &str, code: u32) -> [Vec<u8>; 2] {
    let base = game_manifest(None, name, code);
    let split = game_manifest(Some("config.arm64_v8a"), name, code);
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

/// `deliveryResponse` [21] for the two fixture APKs under `<url>/apk/`, with no hash fields, so only sizes can be
/// checked.
fn offered(url: &str, sizes: [usize; 2]) -> Vec<u8> {
    offered_at(&format!("{url}/apk"), sizes)
}

/// `deliveryResponse` [21] for a base at `<prefix>/base` and an arm64 split at `<prefix>/split`.
fn offered_at(prefix: &str, sizes: [usize; 2]) -> Vec<u8> {
    let split = [
        field(1, b"config.arm64_v8a"),
        int(2, sizes[1]),
        field(5, format!("{prefix}/split").as_bytes()),
    ]
    .concat();
    let data = [
        int(1, sizes[0]),
        field(3, format!("{prefix}/base").as_bytes()),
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
    let apks = game_apks(apks, NAME, CODE);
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
    command(server, data, name).output().expect("run bmac")
}

fn command(server: &ServerGuard, data: &Path, name: &str) -> Command {
    let seed = data.with_extension("seed");
    fs::write(&seed, SEED).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_bmac"));
    command
        .args(["versions", "download", name])
        .env("BMAC_TOKEN_STORE", "memory")
        .env("BMAC_TOKEN_STORE_SEED", &seed)
        .env("BMAC_GOOGLE_BASE_URL", server.url())
        .env("BMAC_VERSIONDB_URL", server.url())
        .env("BMAC_DATA_DIR", data);
    command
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

const RECIPE_NAME: &str = "1.26.71.1";
const RECIPE_CODE: u32 = 972607101;
const RECIPE_LIST: &str = r#"[[972600002,"1.26.0.2",0],[972607101,"1.26.71.1",0]]"#;
const RECIPE_DELIVERY: &str =
    "/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc=972607101&fdcf=1&fdcf=2";
const SUBSTITUTE_DELIVERY: &str =
    "/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc=972600002&fdcf=1&fdcf=2";
const PLAYFAB: &str = "mods/patches/libPlayFabMultiplayer.so";
const MOD: &str = "mods/libmcpelauncher-updates.so";
const LIBMAESDK: &str = "substitutes/1.26.0.2/libmaesdk.so";

/// `len` bytes that differ by `seed`. Not a real library.
fn pattern(seed: usize, len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * seed) % 251) as u8).collect()
}

fn sha256(bytes: &[u8], scratch: &Path) -> String {
    fs::write(scratch, bytes).unwrap();
    let output = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(scratch)
        .output()
        .expect("run shasum");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()[..64].to_owned()
}

fn asked(request: &mockito::Request) -> (usize, usize) {
    let value = request.header("range")[0].to_str().unwrap().to_owned();
    let (start, last) = value
        .strip_prefix("bytes=")
        .and_then(|span| span.split_once('-'))
        .unwrap();
    (start.parse().unwrap(), last.parse().unwrap())
}

/// Fixture launch files for 1.26.71.1's recipe and the mocks that serve them: a PlayFab zip, a graphics zip, the
/// mod as a plain file, and 1.26.0.2's split holding libmaesdk.so, read by ranges. Writes the sources table and the
/// hash file under `dir`.
struct LaunchFixtures {
    dir: PathBuf,
    /// Each launch file as it must end up, under `launch-files/`.
    placed: Vec<(&'static str, Vec<u8>)>,
    /// The archives' names and sizes, in fetch order after libmaesdk.
    archives: Vec<(&'static str, usize)>,
}

impl LaunchFixtures {
    fn serve(server: &mut ServerGuard, dir: &Path) -> Self {
        fs::create_dir_all(dir).unwrap();
        let graphics: Vec<&str> = REQUIRED_LAUNCH_FILES
            .into_iter()
            .filter(|file| file.starts_with("mvk-angle/"))
            .collect();
        let mut placed = vec![
            (LIBMAESDK, pattern(13, 120_000)),
            (PLAYFAB, pattern(3, 90_000)),
            (MOD, pattern(11, 50_000)),
        ];
        for (i, file) in graphics.iter().enumerate() {
            placed.push((file, pattern(17 + i, 30_000 + i)));
        }
        let bytes = |file: &str| &placed.iter().find(|(name, _)| *name == file).unwrap().1;
        let playfab_zip = zip_entries(&[Entry::File("bin/playfab.so", bytes(PLAYFAB))]);
        let graphics_entries: Vec<Entry> = graphics
            .iter()
            .map(|file| Entry::File(file, bytes(file)))
            .collect();
        let graphics_zip = zip_entries(&graphics_entries);
        let module = bytes(MOD).clone();
        let split = zip_entries(&[
            Entry::File("lib/arm64-v8a/libother.so", &[7u8; 40_000]),
            Entry::File("lib/arm64-v8a/libmaesdk.so", bytes(LIBMAESDK)),
        ]);

        let url = server.url();
        let scratch = dir.join("hashing");
        let mut sources = Vec::new();
        let mut archives = Vec::new();
        for (name, body, shape) in [
            (
                "playfab.zip",
                &playfab_zip,
                format!(r#""entries":[{{"entry":"bin/playfab.so","file":"{PLAYFAB}"}}]"#),
            ),
            (
                "graphics.zip",
                &graphics_zip,
                format!(
                    r#""folder":"mvk-angle","entries":[{}]"#,
                    graphics
                        .iter()
                        .map(|file| format!(r#"{{"entry":"{file}","file":"{file}"}}"#))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            ),
            ("mod.so", &module, format!(r#""file":"{MOD}""#)),
        ] {
            sources.push(format!(
                r#"{{"name":"{name}","url":"{url}/public/{name}","size":{},"sha256":"{}",{shape}}}"#,
                body.len(),
                sha256(body, &scratch)
            ));
            archives.push((name, body.len()));
            server
                .mock("GET", format!("/public/{name}").as_str())
                .with_body(body)
                .create();
        }
        fs::write(dir.join("sources.json"), format!("[{}]", sources.join(","))).unwrap();
        let hashes: String = placed
            .iter()
            .map(|(file, bytes)| format!("{}  launch-files/{file}\n", sha256(bytes, &scratch)))
            .collect();
        fs::write(dir.join("hashes"), hashes).unwrap();

        server
            .mock("GET", SUBSTITUTE_DELIVERY)
            .with_body(offered_at(&format!("{url}/other"), [1_000, split.len()]))
            .create();
        let split = Arc::new(split);
        let body = Arc::clone(&split);
        server
            .mock("GET", "/other/split")
            .match_header("range", Matcher::Regex(r"^bytes=\d+-\d+$".into()))
            .match_header("cookie", format!("Fake={COOKIE}").as_str())
            .with_status(206)
            .with_header_from_request("content-range", move |request| {
                let (start, last) = asked(request);
                format!("bytes {start}-{last}/{}", split.len())
            })
            .with_body_from_request(move |request| {
                let (start, last) = asked(request);
                body[start..=last].to_vec()
            })
            .create();
        Self {
            dir: dir.to_path_buf(),
            placed,
            archives,
        }
    }

    fn run(&self, server: &ServerGuard, data: &Path) -> Output {
        command(server, data, RECIPE_NAME)
            .env(SOURCES_ENV, self.dir.join("sources.json"))
            .env(launch::LAUNCH_HASHES_ENV, self.dir.join("hashes"))
            .output()
            .expect("run bmac")
    }
}

/// Serves 1.26.71.1's list entry, Google and its two APKs, each APK asked once; returns their total size.
fn serve_recipe_version(server: &mut ServerGuard, apks: &Path) -> usize {
    let apks = game_apks(apks, RECIPE_NAME, RECIPE_CODE);
    let url = server.url();
    server
        .mock("GET", "/versions.arm64-v8a.json.min")
        .with_body(RECIPE_LIST)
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
        .mock("GET", RECIPE_DELIVERY)
        .with_body(offered(&url, [apks[0].len(), apks[1].len()]))
        .create();
    for (path, apk) in ["/apk/base", "/apk/split"].iter().zip(&apks) {
        server.mock("GET", *path).with_body(apk).expect(1).create();
    }
    server
        .mock("POST", Matcher::Regex("acceptTos".into()))
        .expect(0)
        .create();
    apks[0].len() + apks[1].len()
}

#[test]
fn a_recipe_version_brings_its_launch_files_with_their_progress_lines() {
    let mut server = mockito::Server::new();
    let data = scratch("recipe");
    let apks = serve_recipe_version(&mut server, &data.with_extension("apks"));
    let fixtures = LaunchFixtures::serve(&mut server, &data.with_extension("fixtures"));

    let output = fixtures.run(&server, &data);

    let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
    assert!(output.status.success(), "{stdout}{stderr}");
    let all = format!("{stdout}{stderr}");
    for secret in ["http", COOKIE, "Fake=", "fake-", "feedface", "example.test"] {
        assert!(!all.contains(secret), "{secret:?} printed: {all}");
    }
    let lines: Vec<&str> = stdout.lines().collect();
    let archives: usize = fixtures.archives.iter().map(|(_, size)| size).sum();
    // The hash file carries no sizes, so libmaesdk counts as 0 bytes and its progress is not shown.
    let total = apks + archives;
    assert_eq!(
        lines[0],
        format!("6 files, {:.1} MB", total as f64 / 1_000_000.0)
    );
    let version = data.join("versions").join(RECIPE_NAME);
    assert_eq!(lines.last().copied(), Some(version.to_str().unwrap()));
    let progress: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("% of "))
        .map(|line| line.split(':').next().unwrap())
        .collect();
    assert_eq!(
        progress,
        [FILES[0], FILES[1], "playfab", "graphics", "mod"],
        "{stdout}"
    );
    for (id, (_, size)) in ["playfab", "graphics", "mod"]
        .iter()
        .zip(&fixtures.archives)
    {
        let line = format!("{id}: 100% of {:.1} MB", *size as f64 / 1_000_000.0);
        assert!(lines.contains(&line.as_str()), "{line} in {stdout}");
    }
    assert!(version.join(GAME_LIBRARY).is_file());
    for (file, bytes) in &fixtures.placed {
        assert_eq!(
            &fs::read(data.join("launch-files").join(file)).unwrap(),
            bytes,
            "{file}"
        );
    }

    fs::remove_file(data.join("launch-files").join(MOD)).unwrap();
    let rest = fixtures.run(&server, &data);
    let rest_stdout = text(&rest.stdout);
    assert!(rest.status.success(), "{rest:?}");
    assert_eq!(
        rest_stdout,
        format!(
            "1 file, 0.1 MB\nmod: 100% of 0.1 MB\n{}\n",
            version.display()
        )
    );

    let again = fixtures.run(&server, &data);
    assert_eq!(again.status.code(), Some(1), "{again:?}");
    assert_eq!(
        text(&again.stderr),
        "bmac: game version 1.26.71.1 is already installed\n"
    );
}
