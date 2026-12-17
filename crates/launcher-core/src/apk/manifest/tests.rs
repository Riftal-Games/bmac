use std::io::{self, Cursor, Read};
use std::panic;

use super::axml::StringPool;
use super::*;
use crate::apk::fixture::{
    self, Encoding, Manifest, PACKAGE, SPLIT, VERSION_CODE, VERSION_NAME, Value,
};

const ENCODINGS: [Encoding; 2] = [Encoding::Utf8, Encoding::Utf16];

/// The end element and end namespace chunks the fixture writes after `<manifest>`, 24 bytes each.
const CLOSING_CHUNKS: usize = 48;

/// Parses and turns a panic into a test failure that names the input.
fn parse_without_panic(bytes: &[u8], what: &str) -> Result<ApkInfo, ManifestError> {
    panic::catch_unwind(|| parse(bytes)).unwrap_or_else(|_| panic!("parse panicked on {what}"))
}

fn read_apk(bytes: Vec<u8>) -> Result<ApkInfo, ApkError> {
    read_info_from(Cursor::new(bytes))
}

fn attribute_error(manifest: &Manifest) -> (&'static str, AttributeProblem) {
    match parse(&manifest.to_axml()) {
        Err(ManifestError::Attribute { name, problem }) => (name, problem),
        other => panic!("expected an attribute error, got {other:?}"),
    }
}

#[test]
fn a_base_manifest_gives_package_version_code_and_version_name_in_both_encodings() {
    for encoding in ENCODINGS {
        let info = parse(&Manifest::base(encoding).to_axml()).unwrap();
        assert_eq!(info.package(), PACKAGE, "{encoding:?}");
        assert_eq!(info.version_code(), VERSION_CODE, "{encoding:?}");
        assert_eq!(info.version_name(), Some(VERSION_NAME), "{encoding:?}");
        assert_eq!(info.split(), None, "{encoding:?}");
    }
}

#[test]
fn a_split_manifest_gives_the_split_name_and_no_version_name_in_both_encodings() {
    for encoding in ENCODINGS {
        let info = parse(&Manifest::split(encoding, SPLIT).to_axml()).unwrap();
        assert_eq!(info.package(), PACKAGE, "{encoding:?}");
        assert_eq!(info.version_code(), VERSION_CODE, "{encoding:?}");
        assert_eq!(info.version_name(), None, "{encoding:?}");
        assert_eq!(info.split(), Some(SPLIT), "{encoding:?}");
    }
}

#[test]
fn a_base_apk_is_read_through_the_zip() {
    let info = read_apk(Manifest::base(Encoding::Utf16).to_apk()).unwrap();
    assert_eq!(info.package(), PACKAGE);
    assert_eq!(info.version_code(), VERSION_CODE);
    assert_eq!(info.version_name(), Some(VERSION_NAME));
    assert_eq!(info.split(), None);
}

#[test]
fn a_split_apk_is_read_through_the_zip() {
    let info = read_apk(Manifest::split(Encoding::Utf8, SPLIT).to_apk()).unwrap();
    assert_eq!(info.split(), Some(SPLIT));
    assert_eq!(info.version_name(), None);
}

#[test]
fn the_manifest_is_found_among_other_entries() {
    let manifest = Manifest::base(Encoding::Utf16).to_axml();
    let apk = fixture::zip(&[
        ("classes.dex", b"not dex".as_slice()),
        (crate::apk::MANIFEST_ENTRY, &manifest),
        ("res/raw/readme.txt", b"fixture".as_slice()),
    ]);
    assert_eq!(read_apk(apk).unwrap().package(), PACKAGE);
}

#[test]
fn display_prints_one_tab_separated_line_per_field_with_a_dash_for_missing_values() {
    let base = parse(&Manifest::base(Encoding::Utf16).to_axml()).unwrap();
    assert_eq!(
        base.to_string(),
        "package\torg.example.bmacfixture\nversionCode\t1000001\nversionName\t1.0.1\nsplit\t-"
    );
    let split = parse(&Manifest::split(Encoding::Utf8, SPLIT).to_axml()).unwrap();
    assert_eq!(
        split.to_string(),
        "package\torg.example.bmacfixture\nversionCode\t1000001\nversionName\t-\nsplit\tconfig.arm64_v8a"
    );
}

#[test]
fn every_truncation_of_a_manifest_is_an_error_and_never_a_panic() {
    for manifest in [
        Manifest::base(Encoding::Utf16),
        Manifest::base(Encoding::Utf8),
        Manifest::split(Encoding::Utf16, SPLIT),
    ] {
        let bytes = manifest.to_axml();
        for length in 0..bytes.len() {
            let what = format!("{:?} cut to {length} bytes", manifest.encoding);
            let result = parse_without_panic(&bytes[..length], &what);
            assert!(result.is_err(), "{what} was accepted: {result:?}");
        }
        assert!(parse(&bytes).is_ok());
    }
}

/// The outer header is rewritten to claim the cut length, so the cut reaches the inner chunks.
#[test]
fn truncations_inside_the_chunks_are_errors_until_the_manifest_element_is_whole() {
    for encoding in ENCODINGS {
        let bytes = Manifest::base(encoding).to_axml();
        let element_end = bytes.len() - CLOSING_CHUNKS;
        let whole = parse(&bytes).unwrap();
        for length in 8..bytes.len() {
            let mut cut = bytes[..length].to_vec();
            cut[4..8].copy_from_slice(&(length as u32).to_le_bytes());
            let what = format!("{encoding:?} with inner chunks cut at {length}");
            let result = parse_without_panic(&cut, &what);
            if length < element_end {
                assert!(result.is_err(), "{what} was accepted: {result:?}");
            } else {
                assert_eq!(result.as_ref(), Ok(&whole), "{what}");
            }
        }
    }
}

#[test]
fn changing_any_single_byte_never_panics() {
    for manifest in [
        Manifest::base(Encoding::Utf16),
        Manifest::split(Encoding::Utf8, SPLIT),
    ] {
        let bytes = manifest.to_axml();
        for offset in 0..bytes.len() {
            for value in [0x00, 0x01, 0x7f, 0x80, 0xfe, 0xff] {
                let mut changed = bytes.clone();
                changed[offset] = value;
                parse_without_panic(
                    &changed,
                    &format!(
                        "{:?} with byte {offset} set to {value:#x}",
                        manifest.encoding
                    ),
                )
                .ok();
            }
        }
    }
}

#[test]
fn every_truncation_of_an_apk_is_an_error_and_never_a_panic() {
    let apk = Manifest::base(Encoding::Utf16).to_apk();
    for length in 0..apk.len() {
        let cut = apk[..length].to_vec();
        let result = panic::catch_unwind(|| read_apk(cut))
            .unwrap_or_else(|_| panic!("read panicked on an APK cut to {length} bytes"));
        assert!(result.is_err(), "APK cut to {length} bytes was accepted");
    }
}

/// Offset of the first entry's data: after the 30-byte local header, the name and the extra field.
fn first_entry_data(zip: &[u8]) -> usize {
    let name = u16::from_le_bytes([zip[26], zip[27]]) as usize;
    let extra = u16::from_le_bytes([zip[28], zip[29]]) as usize;
    30 + name + extra
}

/// A zip whose manifest entry holds `size` zero bytes, with its compressed data overwritten, so that
/// reading the entry fails.
fn apk_with_unreadable_manifest(size: usize) -> Vec<u8> {
    let mut apk = fixture::zip(&[(crate::apk::MANIFEST_ENTRY, &vec![0; size])]);
    let start = first_entry_data(&apk);
    for byte in &mut apk[start..start + 16] {
        *byte = 0xff;
    }
    apk
}

#[test]
fn a_manifest_entry_over_the_limit_is_refused_before_it_is_read() {
    let limit = MAX_MANIFEST_BYTES as usize;
    // Control: the overwritten data does break a read of an entry within the limit.
    match read_apk(apk_with_unreadable_manifest(limit)) {
        Err(ApkError::Read(_) | ApkError::Zip(_)) => {}
        other => panic!("expected a read error for the control entry, got {other:?}"),
    }
    match read_apk(apk_with_unreadable_manifest(limit + 1)) {
        Err(ApkError::Manifest(ManifestError::TooLarge { size })) => {
            assert_eq!(size, MAX_MANIFEST_BYTES + 1)
        }
        other => panic!("expected TooLarge, got {other:?}"),
    }
}

#[test]
fn an_entry_that_holds_more_than_it_claims_is_read_only_one_byte_past_the_limit() {
    let lying_entry = io::repeat(0).take(MAX_MANIFEST_BYTES + 100);
    match read_entry(lying_entry, 10) {
        Err(ApkError::Manifest(ManifestError::TooLarge { size })) => {
            assert_eq!(size, MAX_MANIFEST_BYTES + 1)
        }
        other => panic!("expected TooLarge, got {other:?}"),
    }
}

#[test]
fn a_manifest_over_the_limit_is_refused_by_the_parser() {
    let bytes = vec![0; MAX_MANIFEST_BYTES as usize + 1];
    assert_eq!(
        parse(&bytes),
        Err(ManifestError::TooLarge {
            size: MAX_MANIFEST_BYTES + 1
        })
    );
}

#[test]
fn an_apk_without_a_manifest_is_refused() {
    let apk = fixture::zip(&[("classes.dex", b"not dex".as_slice())]);
    assert!(matches!(read_apk(apk), Err(ApkError::NoManifest)));
}

#[test]
fn a_file_that_is_not_a_zip_is_refused() {
    assert!(matches!(
        read_apk(b"not a zip file at all".to_vec()),
        Err(ApkError::Zip(_))
    ));
}

#[test]
fn a_missing_file_is_an_open_error() {
    let error = read_info(Path::new("/nonexistent/bmac-fixture.apk")).unwrap_err();
    assert!(matches!(error, ApkError::Open(_)), "{error:?}");
}

#[test]
fn bytes_that_are_not_binary_xml_are_refused() {
    let pool = fixture::string_pool(&["manifest".to_owned()], Encoding::Utf16);
    assert_eq!(parse(&pool), Err(ManifestError::NotBinaryXml));
}

#[test]
fn the_first_element_must_be_manifest() {
    let manifest = Manifest::base(Encoding::Utf16).element("application");
    assert_eq!(parse(&manifest.to_axml()), Err(ManifestError::NotManifest));
}

#[test]
fn package_and_version_code_are_required() {
    let no_package = Manifest::base(Encoding::Utf16).without("package");
    assert_eq!(
        attribute_error(&no_package),
        ("package", AttributeProblem::Missing)
    );
    let no_code = Manifest::base(Encoding::Utf8).without("versionCode");
    assert_eq!(
        attribute_error(&no_code),
        ("versionCode", AttributeProblem::Missing)
    );
}

#[test]
fn a_version_code_that_is_not_an_integer_is_refused() {
    let manifest =
        Manifest::base(Encoding::Utf16).with("versionCode", true, Value::Str("1000001".to_owned()));
    assert_eq!(
        attribute_error(&manifest),
        ("versionCode", AttributeProblem::NotAnInteger)
    );
}

#[test]
fn a_version_name_that_is_a_resource_reference_is_refused() {
    let manifest =
        Manifest::base(Encoding::Utf16).with("versionName", true, Value::Reference(0x7f0e_0001));
    assert_eq!(
        attribute_error(&manifest),
        ("versionName", AttributeProblem::NotAString)
    );
}

#[test]
fn a_string_attribute_with_only_a_typed_value_and_no_raw_string_is_refused() {
    for name in ["package", "versionName", "split"] {
        let manifest = Manifest::split(Encoding::Utf16, SPLIT).with(
            name,
            false,
            Value::TypedOnly(VERSION_NAME.to_owned()),
        );
        let (refused, problem) = attribute_error(&manifest);
        assert_eq!(
            (refused, problem),
            (name, AttributeProblem::NotAString),
            "{name}"
        );
    }
}

#[test]
fn a_repeated_attribute_is_refused() {
    let manifest = Manifest::base(Encoding::Utf16).with_repeated(
        "package",
        false,
        Value::Str("org.example.other".to_owned()),
    );
    assert_eq!(
        attribute_error(&manifest),
        ("package", AttributeProblem::Repeated)
    );
}

#[test]
fn attributes_match_whatever_their_namespace() {
    let manifest = Manifest::base(Encoding::Utf16)
        .with("package", true, Value::Str(PACKAGE.to_owned()))
        .with("versionCode", false, Value::Int(7));
    let info = parse(&manifest.to_axml()).unwrap();
    assert_eq!(info.package(), PACKAGE);
    assert_eq!(info.version_code(), 7);
}

#[test]
fn values_with_control_characters_are_refused_and_not_repeated_in_the_error() {
    for (name, value) in [
        ("package", "org.example\u{1b}[31m"),
        ("versionName", "1.0\u{1b}[31m"),
        ("split", "config\n.arm64"),
        ("versionName", "1.0 beta"),
        ("package", "org..example"),
        ("split", ""),
    ] {
        let manifest =
            Manifest::base(Encoding::Utf16).with(name, false, Value::Str(value.to_owned()));
        let error = parse(&manifest.to_axml()).unwrap_err();
        assert_eq!(
            error,
            ManifestError::Attribute {
                name: match name {
                    "package" => "package",
                    "versionName" => "versionName",
                    _ => "split",
                },
                problem: AttributeProblem::Refused
            },
            "{value:?}"
        );
        let message = error.to_string();
        assert!(
            !message.contains('\u{1b}') && !message.contains("[31m"),
            "{message:?}"
        );
    }
}

#[test]
fn values_over_their_length_limit_are_refused() {
    let package = format!("org.{}", "a".repeat(MAX_PACKAGE_LEN));
    let manifest = Manifest::base(Encoding::Utf8).with("package", false, Value::Str(package));
    assert_eq!(
        attribute_error(&manifest),
        ("package", AttributeProblem::Refused)
    );
    let name = format!("1.{}", "0".repeat(MAX_VERSION_NAME_LEN));
    let manifest = Manifest::base(Encoding::Utf16).with("versionName", true, Value::Str(name));
    assert_eq!(
        attribute_error(&manifest),
        ("versionName", AttributeProblem::Refused)
    );
}

#[test]
fn a_split_name_long_enough_for_two_byte_utf8_lengths_reads_in_both_encodings() {
    let split = format!("config.{}", "a".repeat(200));
    for encoding in ENCODINGS {
        let info = parse(&Manifest::split(encoding, &split).to_axml()).unwrap();
        assert_eq!(info.split(), Some(split.as_str()), "{encoding:?}");
    }
}

#[test]
fn the_string_pool_reads_utf16_strings_with_the_two_unit_length() {
    let long = "x".repeat(0x8001);
    let strings = vec!["manifest".to_owned(), long.clone()];
    let bytes = fixture::string_pool(&strings, Encoding::Utf16);
    let pool = StringPool::read_chunk(&bytes, 0).unwrap();
    assert_eq!(
        pool.string(1, usize::MAX).unwrap().as_deref(),
        Some(long.as_str())
    );
    assert_eq!(pool.string(0, 16).unwrap().as_deref(), Some("manifest"));
    // Longer than the caller's limit: reported as absent and never decoded.
    assert_eq!(pool.string(1, 16).unwrap(), None);
    assert_eq!(
        pool.string(2, 16),
        Err(ManifestError::BadString { index: 2 })
    );
}

#[test]
fn the_utf8_string_pool_uses_the_byte_length_for_non_ascii_strings() {
    // 3 UTF-16 units, 6 UTF-8 bytes.
    let text = "a\u{e9}\u{20ac}";
    let bytes = fixture::string_pool(&[text.to_owned(), "next".to_owned()], Encoding::Utf8);
    let pool = StringPool::read_chunk(&bytes, 0).unwrap();
    assert_eq!(pool.string(0, 64).unwrap().as_deref(), Some(text));
    assert_eq!(pool.string(1, 64).unwrap().as_deref(), Some("next"));
    // The limit counts bytes in a UTF-8 pool.
    assert_eq!(pool.string(0, 5).unwrap(), None);
}

#[test]
fn the_string_pool_refuses_invalid_utf8() {
    let mut bytes = fixture::string_pool(&["abc".to_owned()], Encoding::Utf8);
    // Header 28, one offset 4, then two length bytes: the string's first byte is at 34.
    bytes[34] = 0xff;
    let pool = StringPool::read_chunk(&bytes, 0).unwrap();
    assert_eq!(
        pool.string(0, 16),
        Err(ManifestError::BadString { index: 0 })
    );
}
