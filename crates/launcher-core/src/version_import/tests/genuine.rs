//! Whose APKs an import takes, in debug and release builds. No request leaves this Mac: the token store is empty, which
//! ends an import before the first one.

use super::*;
use crate::apk::fixture::{Entry, KeyKind, SPLIT, Signer, zip_entries};
use crate::apk::signature::Fingerprint;
use crate::endpoints::Google;
use crate::google::play::PlayError;
use crate::google::play::delivery::DeliveryError;
use crate::http::Http;
use crate::keychain::MemoryStore;
use crate::version_import::genuine::{MINECRAFT_CERTIFICATES, is_minecrafts};

/// Where a child process of a test finds its APKs, and where it is to put its data.
const CHILD: &str = "BMAC_GENUINE_TEST_CHILD";

fn write_apks(folder: &Path, signer: &Signer) {
    let base = manifest(GAME, VERSION);
    let split =
        Manifest::split(Encoding::Utf8, SPLIT).with("package", false, Value::Str(GAME.to_owned()));
    for (name, manifest, entry) in [
        ("base.apk", base, Entry::File("assets/a.json", b"{}")),
        ("split.apk", split, Entry::File(GAME_LIBRARY, b"the game")),
    ] {
        let manifest = manifest.to_axml();
        let zip = zip_entries(&[Entry::File(MANIFEST_ENTRY, &manifest), entry]);
        write(&folder.join(name), &signer.sign(&zip));
    }
}

fn import(folder: &Path) -> ApkImportError {
    let google = Google {
        base: "https://127.0.0.1:1".to_owned(),
    };
    let apks = ["base.apk", "split.apk"].map(|name| folder.join(name));
    let data = folder.join("data");
    let result = import_apks(&Http::new(), &google, &MemoryStore::default(), &data, &apks);
    assert!(!data.exists());
    result.unwrap_err()
}

fn assert_not_genuine(error: &ApkImportError) {
    assert!(
        matches!(error, ApkImportError::NotGenuine { apk: 0, .. }),
        "{error:?}"
    );
}

/// Runs the test `name` again in a child process, whose [`CHILD`] is `folder` and which has `trusted` for the
/// certificate to trust.
fn in_a_child(name: &str, folder: &Path, trusted: &str) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("version_import::tests::genuine::{name}"),
            "--nocapture",
        ])
        .env(CHILD, folder)
        .env(TRUSTED_SIGNER_ENV, trusted)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert!(
        stdout.contains("1 passed"),
        "the child ran no test: {stdout}"
    );
}

/// The certificate is written out again, so that the list cannot change without this test.
#[test]
fn mojangs_certificate_is_the_only_one_pinned() {
    let mojangs = "31be40096f931cd7f11d5e262d2b2c437c44385fb4ecbc1013d95a7435816f9c";
    let mojangs = Fingerprint::from_hex(mojangs).unwrap();
    assert_eq!(MINECRAFT_CERTIFICATES, [mojangs]);
    assert!(is_minecrafts(&mojangs));

    // The kind of key the pinned certificate has.
    let signer = Signer::new(KeyKind::Rsa2048);
    assert!(!MINECRAFT_CERTIFICATES.contains(&signer.fingerprint()));
    let s = Scratch::new("genuine-not-pinned");
    write_apks(&s.0, &signer);
    assert_not_genuine(&import(&s.0));

    // Debug builds take this signer for Minecraft's, but not by the list, which is all a release build has.
    #[cfg(debug_assertions)]
    {
        let trusted = fixture::trusted_signer().fingerprint();
        assert!(is_minecrafts(&trusted));
        assert!(!MINECRAFT_CERTIFICATES.contains(&trusted));
    }
}

#[test]
fn apks_of_a_signer_nothing_names_are_not_genuine() {
    let s = Scratch::new("genuine-stranger");
    let signer = Signer::new(KeyKind::P256);
    assert!(!is_minecrafts(&signer.fingerprint()));
    write_apks(&s.0, &signer);
    assert_not_genuine(&import(&s.0));
}

/// The E2E specs' way in, which must lead nowhere in the app a player has.
#[test]
fn a_debug_build_takes_the_signer_its_environment_names_and_a_release_build_does_not() {
    if let Some(folder) = std::env::var_os(CHILD) {
        let error = import(Path::new(&folder));
        if cfg!(debug_assertions) {
            assert!(
                matches!(
                    error,
                    ApkImportError::Licence(DeliveryError::Setup(PlayError::NotSignedIn))
                ),
                "{error:?}"
            );
        } else {
            assert_not_genuine(&error);
        }
        return;
    }
    let s = Scratch::new("genuine-environment");
    let signer = Signer::new(KeyKind::P256);
    write_apks(&s.0, &signer);
    in_a_child(
        "a_debug_build_takes_the_signer_its_environment_names_and_a_release_build_does_not",
        &s.0,
        &signer.fingerprint().to_string(),
    );
}

#[test]
fn a_variable_that_names_another_signer_or_none_lets_nothing_in() {
    if let Some(folder) = std::env::var_os(CHILD) {
        assert_not_genuine(&import(Path::new(&folder)));
        return;
    }
    let s = Scratch::new("genuine-bad-variable");
    let signer = Signer::new(KeyKind::P256);
    write_apks(&s.0, &signer);
    let other = Signer::new(KeyKind::P256).fingerprint().to_string();
    let cut = &signer.fingerprint().to_string()[..62];
    for named in ["", "1", "*", cut, &other] {
        in_a_child(
            "a_variable_that_names_another_signer_or_none_lets_nothing_in",
            &s.0,
            named,
        );
    }
}
