//! Runs `bmac versions import` with `BMAC_DATA_DIR` pointing at a temp folder and made-up version folders and APKs. For
//! APKs, a mock server is Google and the in-memory token store is seeded with fake values.
//!
//! Debug builds only: a release binary ignores the overrides and would import into the real folder, with the real
//! account.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::{GAME_LIBRARY, GAME_PACKAGES};
use launcher_core::apk::fixture::{
    Encoding, Entry, KeyKind, Manifest, PACKAGE, SPLIT, Signer, Value, trusted_signer, zip_entries,
};
use launcher_core::paths;
use launcher_core::version_import::TRUSTED_SIGNER_ENV;
use mockito::{Matcher, Mock, ServerGuard};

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
        self.command(args).output().expect("run bmac")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bmac"));
        command
            .args(args)
            .current_dir(&self.0)
            .env(paths::DATA_DIR_ENV, self.0.join("data"));
        command
    }

    /// A made-up base APK and its arm64 split, `base.apk` and `split.apk`, signed with the certificate that
    /// [`Self::import`] has bmac trust.
    fn apks(&self) {
        self.apks_signed_by(trusted_signer());
    }

    fn apks_signed_by(&self, signer: &Signer) {
        let of_game = |manifest: Manifest| {
            manifest
                .with("package", false, Value::Str(GAME_PACKAGES[0].to_owned()))
                .with("versionCode", true, Value::Int(972607101))
        };
        let version = Value::Str("1.26.71.1".to_owned());
        let base = Manifest::base(Encoding::Utf8).with("versionName", true, version);
        let split = Manifest::split(Encoding::Utf8, SPLIT);
        for (name, manifest, entry) in [
            ("base.apk", base, Entry::File("assets/a.json", b"{}")),
            ("split.apk", split, Entry::File(GAME_LIBRARY, b"game")),
        ] {
            let manifest = of_game(manifest).to_axml();
            let apk = zip_entries(&[Entry::File(MANIFEST_ENTRY, &manifest), entry]);
            write(&self.0.join(name), &signer.sign(&apk));
        }
    }

    /// Runs `bmac versions import` for `paths` against `google`, with `seed` as the account's stored values.
    fn import(&self, google: &str, seed: &str, paths: &[&str]) -> (Option<i32>, String, String) {
        write(&self.0.join("seed"), seed.as_bytes());
        let output = self
            .command(&[&["versions", "import"], paths].concat())
            .env("BMAC_TOKEN_STORE", "memory")
            .env("BMAC_TOKEN_STORE_SEED", self.0.join("seed"))
            .env("BMAC_GOOGLE_BASE_URL", google)
            .env(
                TRUSTED_SIGNER_ENV,
                trusted_signer().fingerprint().to_string(),
            )
            .output()
            .expect("run bmac");
        let text = |bytes| String::from_utf8(bytes).unwrap();
        let (stdout, stderr) = (text(output.stdout), text(output.stderr));
        for secret in ["fake-", "http", "127.0.0.1", "feedface", "example.test"] {
            assert!(!stdout.contains(secret), "{secret:?} leaked: {stdout}");
            assert!(!stderr.contains(secret), "{secret:?} leaked: {stderr}");
        }
        (output.status.code(), stdout, stderr)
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

const SEED: &str = "account_token=fake-account-token-for-tests\nemail=player@example.test\n\
                    android_id=feedfacecafebeef\ncheckin_consistency_token=fake-consistency-for-tests\n";
const DELIVERY: &str = "/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc=972607101&fdcf=1&fdcf=2";

/// A protobuf field `tag` that holds `value`, which is shorter than 128 bytes.
fn field(tag: usize, value: &[u8]) -> Vec<u8> {
    let mut out = vec![(tag << 3 | 2) as u8];
    if tag > 15 {
        out = vec![(tag << 3 | 2) as u8 & 0x7f | 0x80, (tag >> 4) as u8];
    }
    out.push(u8::try_from(value.len()).unwrap());
    out.extend_from_slice(value);
    out
}

/// Google with an account that has nothing left to do, and `delivery` as the answer about 1.26.71.1.
fn google(delivery: &[u8]) -> (ServerGuard, Mock) {
    let mut server = mockito::Server::new();
    server
        .mock("POST", "/auth")
        .with_body("Auth=fake-auth-for-tests\n")
        .create();
    server.mock("GET", "/fdfe/userSettings").create();
    server
        .mock("GET", "/fdfe/toc")
        .with_body(field(1, &field(6, &[])))
        .create();
    let asked = server
        .mock("GET", DELIVERY)
        .with_body(field(1, &field(21, delivery)))
        .expect(1)
        .create();
    (server, asked)
}

/// `deliveryResponse` with a base APK of one byte.
fn offered() -> Vec<u8> {
    let size = [1 << 3, 1];
    let url = field(3, b"https://play.example.test/fake-url");
    field(2, &[size.as_slice(), &url].concat())
}

#[test]
fn versions_import_installs_apks_once_google_play_offers_their_version() {
    let s = Scratch::new("apks");
    s.apks();
    let (server, asked) = google(&offered());
    let before = ["base.apk", "split.apk"].map(|name| fs::read(s.0.join(name)).unwrap());

    let (code, stdout, stderr) = s.import(&server.url(), SEED, &["split.apk", "base.apk"]);

    assert_eq!((code, &*stdout, &*stderr), (Some(0), "1.26.71.1\n", ""));
    asked.assert();
    assert_eq!(s.installed(), "1.26.71.1\n");
    let version = s.0.join("data/versions/1.26.71.1");
    assert_eq!(fs::read(version.join(GAME_LIBRARY)).unwrap(), b"game");
    assert_eq!(fs::read(version.join("assets/a.json")).unwrap(), b"{}");
    let after = ["base.apk", "split.apk"].map(|name| fs::read(s.0.join(name)).unwrap());
    assert_eq!(after, before);
}

#[test]
fn versions_import_of_apks_tells_no_sign_in_a_refusal_and_no_connection_apart_and_writes_nothing() {
    let s = Scratch::new("apks-refused");
    s.apks();
    let (not_purchased, _) = google(&[1 << 3, 3]);
    let (offering, _) = google(&offered());
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    for (google, seed, reason) in [
        (
            offering.url(),
            "",
            "sign in to Google first: bmac imports APKs only once Google Play confirms that the signed-in account may \
             download their version (Google Play setup failed: not signed in)",
        ),
        (
            not_purchased.url(),
            SEED,
            "Google Play offers no download of this version to this account: the account does not own the game, or \
             this version is not offered to it (status 3)",
        ),
        (
            format!("http://{closed}"),
            SEED,
            "no connection to Google Play, which has to confirm that the signed-in account may download this version \
             (Google Play setup failed: could not reach Google: could not connect to the server)",
        ),
    ] {
        assert_eq!(
            s.import(&google, seed, &["base.apk", "split.apk"]),
            (Some(1), String::new(), format!("bmac: {reason}\n"))
        );
        assert!(!s.0.join("data").exists());
    }
}

#[test]
fn versions_import_of_apks_without_the_arm64_split_names_it_and_leaves_nothing() {
    let s = Scratch::new("apks-no-split");
    s.apks();
    let (server, _) = google(&offered());
    let refused = |reason: &str| (Some(1), String::new(), format!("bmac: {reason}\n"));
    assert_eq!(
        s.import(&server.url(), SEED, &["base.apk"]),
        refused(
            "the APKs have no lib/arm64-v8a/libminecraftpe.so; add the arm64-v8a split APK of the same version"
        )
    );
    assert_eq!(fs::read_dir(s.0.join("data/versions")).unwrap().count(), 0);
    s.game("a folder", GAME_PACKAGES[0], "1.0");
    assert_eq!(
        s.import(&server.url(), SEED, &["base.apk", "a folder"]),
        refused("could not open APK 2: it is not a file")
    );
    assert_eq!(s.import(&server.url(), SEED, &[]).0, Some(2));
}

#[test]
fn versions_import_refuses_apks_minecraft_did_not_sign_with_a_line_of_their_own_and_asks_google_nothing()
 {
    let s = Scratch::new("apks-not-genuine");
    s.apks();
    let genuine = fs::read(s.0.join("base.apk")).unwrap();
    let mut server = mockito::Server::new();
    let silent = ["GET", "POST"].map(|method| server.mock(method, Matcher::Any).expect(0).create());
    let refused = |apk: u8, why: &str| {
        let line = format!(
            "bmac: APK {apk} does not carry Minecraft's own signature, so bmac does not import it: {why}\n"
        );
        (Some(1), String::new(), line)
    };
    let import = || s.import(&server.url(), SEED, &["base.apk", "split.apk"]);

    s.apks_signed_by(&Signer::new(KeyKind::P256));
    assert_eq!(
        import(),
        refused(1, "it is signed with another certificate")
    );
    write(&s.0.join("base.apk"), &genuine);
    assert_eq!(
        import(),
        refused(2, "it is signed with another certificate")
    );

    s.apks();
    let mut changed = fs::read(s.0.join("split.apk")).unwrap();
    // The first entry's time.
    changed[10] ^= 1;
    write(&s.0.join("split.apk"), &changed);
    assert_eq!(import(), refused(2, "it has changed since it was signed"));

    assert!(!s.0.join("data").exists());
    silent.iter().for_each(Mock::assert);
}

#[test]
fn versions_import_of_a_folder_asks_google_nothing() {
    let s = Scratch::new("folder-offline");
    s.game("a folder", GAME_PACKAGES[0], "1.26.71.1");
    let mut server = mockito::Server::new();
    let silent = ["GET", "POST"].map(|method| server.mock(method, Matcher::Any).expect(0).create());
    assert_eq!(
        s.import(&server.url(), "", &["a folder"]),
        (Some(0), "1.26.71.1\n".to_owned(), String::new())
    );
    silent.iter().for_each(Mock::assert);
}

#[test]
fn versions_import_of_one_path_that_is_not_there_takes_it_for_neither_a_folder_nor_an_apk() {
    let s = Scratch::new("missing");
    for path in ["missing.apk", "missing folder"] {
        s.assert_refused(
            path,
            "could not open the folder or APK: No such file or directory (os error 2)",
        );
    }
    assert!(!s.0.join("data").exists());
}
