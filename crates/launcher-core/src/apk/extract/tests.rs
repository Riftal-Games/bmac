use super::name::{self, EntryName, MAX_COMPONENT_BYTES, MAX_NAME_BYTES, NameProblem};
use std::io::{self, Read};

use super::{GAME_LIBRARY, ancestors, copy_bounded};

fn components(raw: &str) -> Vec<&str> {
    name::check(raw.as_bytes()).unwrap().components
}

#[test]
fn ordinary_names_are_split_into_components() {
    assert_eq!(
        name::check(b"assets/textures/stone.png"),
        Ok(EntryName {
            components: vec!["assets", "textures", "stone.png"],
            is_dir: false
        })
    );
    assert_eq!(
        name::check(b"assets/textures/"),
        Ok(EntryName {
            components: vec!["assets", "textures"],
            is_dir: true
        })
    );
    assert_eq!(
        components("AndroidManifest.xml"),
        vec!["AndroidManifest.xml"]
    );
    assert_eq!(
        components("..hidden/a..b/..."),
        vec!["..hidden", "a..b", "..."]
    );
}

#[test]
fn names_that_could_leave_the_folder_are_refused() {
    let cases: &[(&[u8], NameProblem)] = &[
        (b"", NameProblem::Empty),
        (b"/", NameProblem::Absolute),
        (b"/etc/passwd", NameProblem::Absolute),
        (b"..", NameProblem::DotComponent),
        (b"../a", NameProblem::DotComponent),
        (b"a/../b", NameProblem::DotComponent),
        (b"a/..", NameProblem::DotComponent),
        (b"a/../", NameProblem::DotComponent),
        (b"./a", NameProblem::DotComponent),
        (b"a/./b", NameProblem::DotComponent),
        (b"a//b", NameProblem::EmptyComponent),
        (b"a//", NameProblem::EmptyComponent),
        (b"a\\..\\b", NameProblem::Backslash),
        (b"..\\a", NameProblem::Backslash),
        (b"C:\\a", NameProblem::Backslash),
        (b"a\0b", NameProblem::Control),
        (b"a/b\r", NameProblem::Control),
        (b"a\x7f", NameProblem::Control),
        ("a/\u{85}b".as_bytes(), NameProblem::Control),
        (b"a/\xff", NameProblem::NotUtf8),
        (b"\xc0\xaf..", NameProblem::NotUtf8),
    ];
    for (raw, problem) in cases {
        assert_eq!(
            name::check(raw).map(|name| name.components.len()),
            Err(*problem),
            "{raw:?}"
        );
    }
}

#[test]
fn look_alike_separators_and_dots_are_ordinary_characters() {
    // Fullwidth and division slashes, and a one-dot leader, are not separators on macOS: the names stay inside.
    assert_eq!(
        components("assets/\u{ff0e}\u{ff0e}"),
        vec!["assets", "\u{ff0e}\u{ff0e}"]
    );
    assert_eq!(
        components("assets/a\u{2215}b"),
        vec!["assets", "a\u{2215}b"]
    );
    assert_eq!(
        components("assets/\u{2024}\u{2024}"),
        vec!["assets", "\u{2024}\u{2024}"]
    );
}

#[test]
fn overlong_names_are_refused() {
    let component = "a".repeat(MAX_COMPONENT_BYTES);
    assert!(name::check(format!("assets/{component}").as_bytes()).is_ok());
    let component = "a".repeat(MAX_COMPONENT_BYTES + 1);
    assert_eq!(
        name::check(format!("assets/{component}").as_bytes()),
        Err(NameProblem::TooLong)
    );
    let long = "ab/".repeat(MAX_NAME_BYTES / 3 + 1);
    assert_eq!(name::check(long.as_bytes()), Err(NameProblem::TooLong));
}

#[test]
fn the_layout_mapping_follows_upstreams_extractor() {
    let cases: &[(&str, Option<&str>)] = &[
        ("assets/a.txt", Some("assets/a.txt")),
        ("assets/sub/b.json", Some("assets/sub/b.json")),
        ("res/raw/c.ogg", Some("assets/c.ogg")),
        ("res/raw/sub/d.ogg", Some("assets/sub/d.ogg")),
        ("res/drawable-xxxhdpi-v4/icon.png", Some("assets/icon.png")),
        (GAME_LIBRARY, Some(GAME_LIBRARY)),
        ("lib/x86_64/libfoo.so", Some("lib/x86_64/libfoo.so")),
        ("res/drawable-xxxhdpi-v4/other.png", None),
        ("res/drawable-xxhdpi-v4/icon.png", None),
        ("res/raw", None),
        ("assets", None),
        ("lib", None),
        ("Assets/a.txt", None),
        ("LIB/arm64-v8a/libminecraftpe.so", None),
        ("AndroidManifest.xml", None),
        ("classes.dex", None),
        ("resources.arsc", None),
        ("META-INF/MANIFEST.MF", None),
    ];
    for (raw, expected) in cases {
        let mapped = name::destination(&components(raw)).map(|parts| parts.join("/"));
        assert_eq!(mapped.as_deref(), *expected, "{raw}");
    }
}

#[test]
fn ancestors_lists_the_folders_above_a_path() {
    assert_eq!(ancestors("a/b/c").collect::<Vec<_>>(), vec!["a", "a/b"]);
    assert_eq!(ancestors("a").count(), 0);
}

#[test]
fn a_copy_reads_at_most_one_byte_past_the_declared_size() {
    // A source far longer than declared, as a deflate bomb would inflate to.
    let source = io::repeat(1).take(1 << 20);
    let mut written = Vec::new();
    assert_eq!(copy_bounded(source, 10, &mut written).unwrap(), 11);
    assert_eq!(written.len(), 11);

    let mut written = Vec::new();
    assert_eq!(copy_bounded(&b"exact"[..], 5, &mut written).unwrap(), 5);
    assert_eq!(written, b"exact");
}
