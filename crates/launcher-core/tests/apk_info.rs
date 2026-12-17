//! `apk::fixture` checked against a third-party AXML reader, and fixture APKs read from disk.
//!
//! The fixture files are written under Cargo's per-target temporary directory, outside the repo tree that git
//! sees, so `bmac apk info` can be tried on them by hand after a test run.

use std::fs;
use std::path::PathBuf;

use apk_info_axml::AXML;
use launcher_core::apk::fixture::{Encoding, Manifest, PACKAGE, SPLIT, VERSION_CODE, VERSION_NAME};
use launcher_core::apk::{self, ApkError};

fn fixture_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("apk-fixtures");
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_third_party_reader_reads_the_fixture_manifests_the_same_way() {
    for encoding in [Encoding::Utf8, Encoding::Utf16] {
        for (manifest, version_name, split) in [
            (Manifest::base(encoding), Some(VERSION_NAME), None),
            (Manifest::split(encoding, SPLIT), None, Some(SPLIT)),
        ] {
            let bytes = manifest.to_axml();
            let theirs = AXML::new(&mut bytes.as_slice(), None)
                .unwrap_or_else(|error| panic!("{encoding:?}: {error:?}"));
            let root = &theirs.root;
            let what = format!("{encoding:?} {:?}", theirs.get_xml_string());
            assert_eq!(root.name(), "manifest", "{what}");
            assert_eq!(root.attr("package"), Some(PACKAGE), "{what}");
            assert_eq!(
                root.attr("versionCode"),
                Some(VERSION_CODE.to_string().as_str()),
                "{what}"
            );
            assert_eq!(root.attr("versionName"), version_name, "{what}");
            assert_eq!(root.attr("split"), split, "{what}");

            let ours = apk::manifest::parse(&bytes).unwrap();
            assert_eq!(ours.package(), PACKAGE);
            assert_eq!(ours.version_code(), VERSION_CODE);
            assert_eq!(ours.version_name(), version_name);
            assert_eq!(ours.split(), split);
        }
    }
}

#[test]
fn fixture_apks_written_to_disk_are_read_back() {
    let dir = fixture_dir();
    let base = dir.join("fixture-base.apk");
    let split = dir.join("fixture-split.apk");
    fs::write(&base, Manifest::base(Encoding::Utf16).to_apk()).unwrap();
    fs::write(&split, Manifest::split(Encoding::Utf8, SPLIT).to_apk()).unwrap();

    let info = apk::read_info(&base).unwrap();
    assert_eq!(
        (
            info.package(),
            info.version_code(),
            info.version_name(),
            info.split()
        ),
        (PACKAGE, VERSION_CODE, Some(VERSION_NAME), None)
    );
    let info = apk::read_info(&split).unwrap();
    assert_eq!(
        (
            info.package(),
            info.version_code(),
            info.version_name(),
            info.split()
        ),
        (PACKAGE, VERSION_CODE, None, Some(SPLIT))
    );
}

#[test]
fn a_file_cut_in_half_is_refused() {
    let path = fixture_dir().join("fixture-truncated.apk");
    let apk = Manifest::base(Encoding::Utf16).to_apk();
    fs::write(&path, &apk[..apk.len() / 2]).unwrap();
    let error = apk::read_info(&path).unwrap_err();
    assert!(matches!(error, ApkError::Zip(_)), "{error:?}");
}
