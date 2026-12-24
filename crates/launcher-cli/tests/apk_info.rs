//! Runs `bmac apk info` on made-up APKs. It only reads the file it is given.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use launcher_core::apk::fixture::{Encoding, KeyKind, Manifest, PACKAGE, Scheme, Signer};

/// A file removed when the test ends, passed or failed.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn info(name: &str, apk: &[u8]) -> (Option<i32>, String, String) {
    let name = format!("bmac-cli-apk-info-{}-{name}", std::process::id());
    let file = Temp(std::env::temp_dir().join(name));
    fs::write(&file.0, apk).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(["apk", "info"])
        .arg(&file.0)
        .output()
        .expect("run bmac");
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (
        output.status.code(),
        text(output.stdout),
        text(output.stderr),
    )
}

#[test]
fn apk_info_ends_with_the_signing_certificates_sha256_or_why_there_is_none() {
    let unsigned = Manifest::base(Encoding::Utf8).to_apk();
    let signer = Signer::new(KeyKind::Rsa2048);
    let signed = signer.sign(&unsigned);
    let v3 = signer.sign_as(&unsigned, Scheme::V3, 0x0101);
    let mut changed = signed.clone();
    // The first entry's time, which leaves the manifest readable.
    changed[10] ^= 1;
    let certificate = signer.fingerprint().to_string();
    for (name, apk, line) in [
        ("signed", &signed, &*certificate),
        ("v3", &v3, &*certificate),
        (
            "unsigned",
            &unsigned,
            "no valid signature: it has no v2 or v3 signature",
        ),
        (
            "changed",
            &changed,
            "no valid signature: it has changed since it was signed",
        ),
    ] {
        let expected = format!(
            "package\t{PACKAGE}\nversionCode\t1000001\nversionName\t1.0.1\nsplit\t-\nsigner\t{line}\n"
        );
        assert_eq!(info(name, apk), (Some(0), expected, String::new()));
    }
}

#[test]
fn apk_info_of_what_is_no_apk_prints_nothing_but_the_reason() {
    let (code, stdout, stderr) = info("no-apk", b"not an APK");
    assert_eq!((code, &*stdout), (Some(1), ""));
    assert!(
        stderr.starts_with("bmac: the APK is not a readable zip file: "),
        "{stderr}"
    );
}
