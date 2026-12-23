use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;

use super::*;
use crate::apk::MANIFEST_ENTRY;
use crate::apk::extract::GAME_LIBRARY;
use crate::paths;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-profiles-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A version folder as `apk::extract` leaves it, with empty stand-ins for the two files `installed` checks.
fn install(data_dir: &Path, name: &str) {
    let folder = paths::versions_dir(data_dir).join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
}

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join(PROFILES_FILE)
}

fn stored(data_dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(file(data_dir)).unwrap()).unwrap()
}

fn ids(profiles: &[Profile]) -> Vec<&str> {
    profiles.iter().map(Profile::id).collect()
}

/// Runs `call` against a file holding `bytes`, checks it fails, and checks the file's bytes are unchanged.
fn refused_and_untouched(
    test: &str,
    bytes: &[u8],
    call: impl FnOnce(&Path) -> Result<(), ProfileError>,
) -> ProfileError {
    let data = scratch(test);
    fs::write(file(&data), bytes).unwrap();
    let error = call(&data).unwrap_err();
    assert_eq!(fs::read(file(&data)).unwrap(), bytes, "{error:?}");
    error
}

const ONE_PROFILE: &str =
    r#"{"schema":1,"next_id":2,"profiles":[{"id":"p1","name":"Default","version":null}]}"#;

#[test]
fn the_first_list_writes_a_default_profile_with_the_newest_installed_version() {
    let data = scratch("first-newest");
    install(&data, "1.21.72.01");
    install(&data, "1.21.100.1");
    let profiles = list(&data).unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id(), "p1");
    assert_eq!(profiles[0].name(), "Default");
    assert_eq!(profiles[0].version(), Some("1.21.100.1"));
    assert_eq!(
        stored(&data),
        serde_json::json!({
            "schema": 2,
            "next_id": 2,
            "profiles": [{ "id": "p1", "name": "Default", "version": "1.21.100.1", "window": null }],
        })
    );
}

#[test]
fn the_first_list_with_nothing_installed_gives_the_default_no_version() {
    let data = scratch("first-none");
    let profiles = list(&data).unwrap();
    assert_eq!(ids(&profiles), ["p1"]);
    assert_eq!(profiles[0].version(), None);
    assert_eq!(
        stored(&data)["profiles"][0]["version"],
        serde_json::Value::Null
    );
}

#[test]
fn a_missing_data_folder_is_created() {
    let data = scratch("missing").join("bmac");
    assert_eq!(ids(&list(&data).unwrap()), ["p1"]);
    assert!(file(&data).is_file());
}

#[test]
fn a_linked_data_folder_is_refused_and_nothing_is_written() {
    let real = scratch("linked-real");
    let data = scratch("linked").join("data");
    symlink(&real, &data).unwrap();
    let error = list(&data).unwrap_err();
    assert!(matches!(error, ProfileError::LinkedFolder), "{error:?}");
    assert!(!file(&real).exists());
}

#[test]
fn a_later_list_reads_the_file_and_installing_does_not_change_the_default() {
    let data = scratch("later");
    list(&data).unwrap();
    install(&data, "1.21.72.01");
    let profiles = list(&data).unwrap();
    assert_eq!(ids(&profiles), ["p1"]);
    assert_eq!(profiles[0].version(), None);
}

#[test]
fn create_appends_in_creation_order_with_fresh_ids() {
    let data = scratch("create");
    let second = create(&data, "Survival", Some("1.21.72.01")).unwrap();
    assert_eq!(second.id(), "p2");
    assert_eq!(second.name(), "Survival");
    assert_eq!(second.version(), Some("1.21.72.01"));
    let third = create(&data, "Creative", None).unwrap();
    assert_eq!(third.id(), "p3");
    assert_eq!(third.version(), None);
    assert_eq!(ids(&list(&data).unwrap()), ["p1", "p2", "p3"]);
    assert_eq!(stored(&data)["next_id"], 4);
}

#[test]
fn duplicate_appends_a_copy_with_the_version_and_window_and_a_fresh_id() {
    let data = scratch("duplicate");
    create(&data, "Survival", Some("1.21.72.01")).unwrap();
    set_window(&data, "p2", Some(size(1600, 900))).unwrap();
    let last = create(&data, "Creative", None).unwrap();
    delete(&data, last.id()).unwrap();
    create(&data, "Hardcore", None).unwrap();
    let before = list(&data).unwrap();

    let copy = duplicate(&data, "p2").unwrap();
    assert_eq!(copy.id(), "p5");
    assert_eq!(copy.name(), "Survival copy");
    assert_eq!(copy.version(), Some("1.21.72.01"));
    assert_eq!(copy.window(), Some(size(1600, 900)));
    let after = list(&data).unwrap();
    assert_eq!(after[..3], before);
    assert_eq!(after[3..], [copy]);
    assert_eq!(stored(&data)["next_id"], 6);
}

#[test]
fn duplicate_keeps_no_version_and_no_window_as_none() {
    let data = scratch("duplicate-none");
    let copy = duplicate(&data, "p1").unwrap();
    assert_eq!((copy.id(), copy.name()), ("p2", "Default copy"));
    assert_eq!((copy.version(), copy.window()), (None, None));
    assert_eq!(ids(&list(&data).unwrap()), ["p1", "p2"]);
}

#[test]
fn a_copy_of_a_long_name_keeps_the_suffix_within_40_characters() {
    let data = scratch("duplicate-long");
    let spaced = format!("{} {}", "a".repeat(34), "b".repeat(5));
    let joiners = "\u{200d}".repeat(40);
    for (name, expected) in [
        ("é".repeat(35), format!("{} copy", "é".repeat(35))),
        ("é".repeat(36), format!("{} copy", "é".repeat(35))),
        (
            "\u{1f600}".repeat(40),
            format!("{} copy", "\u{1f600}".repeat(35)),
        ),
        (spaced, format!("{} copy", "a".repeat(34))),
        (joiners, format!("{} copy", "\u{200d}".repeat(35))),
    ] {
        let source = create(&data, &name, None).unwrap();
        let copy = duplicate(&data, source.id()).unwrap();
        assert_eq!(copy.name(), expected);
        assert!(copy.name().chars().count() <= NAME_MAX_CHARS);
        assert_eq!(checked_name(copy.name()).unwrap(), copy.name());
        assert_eq!(list(&data).unwrap().last(), Some(&copy));
    }
}

#[test]
fn duplicating_an_unknown_id_is_refused_and_the_file_untouched() {
    let error =
        refused_and_untouched(
            "duplicate-unknown",
            ONE_PROFILE.as_bytes(),
            |data| match duplicate(data, "p9") {
                Err(DuplicateError::Profiles(error)) => Err(error),
                other => panic!("{other:?}"),
            },
        );
    assert!(
        matches!(&error, ProfileError::UnknownId { id } if id == "p9"),
        "{error:?}"
    );
}

#[test]
fn duplicate_names_are_allowed() {
    let data = scratch("duplicates");
    create(&data, "Default", None).unwrap();
    let names: Vec<String> = list(&data)
        .unwrap()
        .iter()
        .map(|profile| profile.name().to_owned())
        .collect();
    assert_eq!(names, ["Default", "Default"]);
}

#[test]
fn an_id_is_never_reused_after_a_delete() {
    let data = scratch("no-reuse");
    create(&data, "Two", None).unwrap();
    let three = create(&data, "Three", None).unwrap();
    delete(&data, three.id()).unwrap();
    assert_eq!(create(&data, "Four", None).unwrap().id(), "p4");
    delete(&data, "p1").unwrap();
    assert_eq!(create(&data, "Five", None).unwrap().id(), "p5");
    assert_eq!(ids(&list(&data).unwrap()), ["p2", "p4", "p5"]);
}

#[test]
fn rename_changes_only_the_name() {
    let data = scratch("rename");
    create(&data, "Old", Some("1.21.72.01")).unwrap();
    let renamed = rename(&data, "p2", "  New name  ").unwrap();
    assert_eq!(renamed.id(), "p2");
    assert_eq!(renamed.name(), "New name");
    assert_eq!(renamed.version(), Some("1.21.72.01"));
    assert_eq!(list(&data).unwrap()[1], renamed);
}

#[test]
fn set_version_changes_only_the_version() {
    let data = scratch("set-version");
    let changed = set_version(&data, "p1", "1.21.80.3").unwrap();
    assert_eq!(changed.name(), "Default");
    assert_eq!(changed.version(), Some("1.21.80.3"));
    assert_eq!(list(&data).unwrap(), [changed]);
}

fn size(width: u32, height: u32) -> WindowSize {
    WindowSize::new(width, height).unwrap()
}

#[test]
fn set_window_changes_only_the_window_and_none_clears_it() {
    let data = scratch("set-window");
    create(&data, "Survival", Some("1.21.72.01")).unwrap();
    let changed = set_window(&data, "p2", Some(size(1600, 900))).unwrap();
    assert_eq!(changed.name(), "Survival");
    assert_eq!(changed.version(), Some("1.21.72.01"));
    assert_eq!(changed.window(), Some(size(1600, 900)));
    assert_eq!(
        stored(&data)["profiles"],
        serde_json::json!([
            { "id": "p1", "name": "Default", "version": null, "window": null },
            { "id": "p2", "name": "Survival", "version": "1.21.72.01", "window": { "width": 1600, "height": 900 } },
        ])
    );
    assert_eq!(list(&data).unwrap()[1], changed);

    rename(&data, "p2", "Creative").unwrap();
    let kept = set_version(&data, "p2", "1.21.80.3").unwrap();
    assert_eq!(kept.window(), Some(size(1600, 900)));

    let cleared = set_window(&data, "p2", None).unwrap();
    assert_eq!(cleared.window(), None);
    assert_eq!(cleared.version(), Some("1.21.80.3"));
    assert_eq!(list(&data).unwrap()[1], cleared);
}

#[test]
fn a_window_size_is_from_640x360_to_7680x4320() {
    for (width, height) in [(640, 360), (640, 4320), (7680, 360), (7680, 4320)] {
        let size = size(width, height);
        assert_eq!((size.width(), size.height()), (width, height));
    }
    for (width, height) in [
        (639, 360),
        (640, 359),
        (7681, 4320),
        (7680, 4321),
        (0, 0),
        (u32::MAX, 900),
    ] {
        assert_eq!(
            WindowSize::new(width, height),
            Err(BadWindowSize),
            "{width}x{height}"
        );
    }
}

#[test]
fn a_schema_1_file_loses_nothing_and_the_next_write_makes_it_schema_2() {
    let data = scratch("schema-1");
    let old = br#"{"schema":1,"next_id":7,"profiles":[{"id":"p3","name":"Survival","version":"1.21.72.01"},{"id":"p1","name":"Default","version":null}]}"#;
    fs::write(file(&data), old).unwrap();
    let profiles = list(&data).unwrap();
    assert_eq!(
        serde_json::to_value(&profiles).unwrap(),
        serde_json::json!([
            { "id": "p3", "name": "Survival", "version": "1.21.72.01", "window": null },
            { "id": "p1", "name": "Default", "version": null, "window": null },
        ])
    );
    assert_eq!(fs::read(file(&data)).unwrap(), old);

    set_window(&data, "p1", Some(size(1600, 900))).unwrap();
    assert_eq!(
        stored(&data),
        serde_json::json!({
            "schema": 2,
            "next_id": 7,
            "profiles": [
                { "id": "p3", "name": "Survival", "version": "1.21.72.01", "window": null },
                { "id": "p1", "name": "Default", "version": null, "window": { "width": 1600, "height": 900 } },
            ],
        })
    );
    assert_eq!(create(&data, "New", None).unwrap().id(), "p7");
}

#[test]
fn delete_removes_the_profile_and_keeps_the_order() {
    let data = scratch("delete");
    create(&data, "Two", None).unwrap();
    create(&data, "Three", None).unwrap();
    delete(&data, "p2").unwrap();
    assert_eq!(ids(&list(&data).unwrap()), ["p1", "p3"]);
}

#[test]
fn deleting_the_last_profile_is_refused() {
    let data = scratch("delete-last");
    list(&data).unwrap();
    let before = fs::read(file(&data)).unwrap();
    let error = delete(&data, "p1").unwrap_err();
    assert!(matches!(error, ProfileError::LastProfile), "{error:?}");
    assert_eq!(fs::read(file(&data)).unwrap(), before);
}

#[test]
fn an_unknown_id_is_its_own_error() {
    let data = scratch("unknown");
    for error in [
        rename(&data, "p9", "Name").unwrap_err(),
        set_version(&data, "p9", "1.21.72.01").unwrap_err(),
        set_window(&data, "p9", None).unwrap_err(),
        delete(&data, "p9").unwrap_err(),
    ] {
        assert!(
            matches!(&error, ProfileError::UnknownId { id } if id == "p9"),
            "{error:?}"
        );
    }
}

#[test]
fn names_are_trimmed_and_hold_1_to_40_characters() {
    let data = scratch("name-length");
    assert_eq!(create(&data, " \tA\n ", None).unwrap().name(), "A");
    let forty = "é".repeat(40);
    assert_eq!(create(&data, &forty, None).unwrap().name(), forty);
    for bad in ["", "   ", &"é".repeat(41), &"a".repeat(41)] {
        let error = create(&data, bad, None).unwrap_err();
        assert!(matches!(error, ProfileError::BadName), "{bad:?}: {error:?}");
        let error = rename(&data, "p1", bad).unwrap_err();
        assert!(matches!(error, ProfileError::BadName), "{bad:?}: {error:?}");
    }
    assert_eq!(list(&data).unwrap().len(), 3);
}

#[test]
fn names_with_control_characters_are_refused() {
    let data = scratch("name-control");
    for bad in ["a\tb", "a\nb", "a\u{7f}b", "a\u{0}b", "a\u{85}b"] {
        let error = create(&data, bad, None).unwrap_err();
        assert!(matches!(error, ProfileError::BadName), "{bad:?}: {error:?}");
        let error = rename(&data, "p1", bad).unwrap_err();
        assert!(matches!(error, ProfileError::BadName), "{bad:?}: {error:?}");
    }
    assert_eq!(list(&data).unwrap()[0].name(), "Default");
}

#[test]
fn names_with_format_or_line_separator_characters_are_refused() {
    let data = scratch("name-format");
    for bad in [
        "a\u{202e}b",
        "a\u{2028}b",
        "a\u{2029}b",
        "a\u{200b}b",
        "a\u{200e}b",
        "a\u{2066}b",
        "a\u{feff}b",
        "a\u{ad}b",
        "a\u{e0041}b",
    ] {
        let error = create(&data, bad, None).unwrap_err();
        assert!(matches!(error, ProfileError::BadName), "{bad:?}: {error:?}");
        let error = rename(&data, "p1", bad).unwrap_err();
        assert!(matches!(error, ProfileError::BadName), "{bad:?}: {error:?}");
    }
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} home";
    let persian = "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}";
    for good in [
        "My world",
        "a\u{a0}b",
        "Été 2026",
        "日本語",
        "\u{1f600} fun",
        family,
        persian,
    ] {
        assert_eq!(create(&data, good, None).unwrap().name(), good);
    }
}

#[test]
fn a_version_must_be_a_plain_version_name() {
    let data = scratch("version-name");
    for bad in [
        "",
        "..",
        "../1.21",
        "1.21/72",
        ".hidden",
        "1.21 72",
        &"1".repeat(65),
    ] {
        let error = create(&data, "Name", Some(bad)).unwrap_err();
        assert!(
            matches!(error, ProfileError::BadVersion),
            "{bad:?}: {error:?}"
        );
        let error = set_version(&data, "p1", bad).unwrap_err();
        assert!(
            matches!(error, ProfileError::BadVersion),
            "{bad:?}: {error:?}"
        );
    }
    assert_eq!(ids(&list(&data).unwrap()), ["p1"]);
}

#[test]
fn a_file_that_is_not_valid_json_is_an_error_and_never_overwritten() {
    for (test, bytes) in [
        ("bad-json", &b"{not json"[..]),
        ("bad-utf8", &b"\xff\xfe"[..]),
        ("empty", &b""[..]),
    ] {
        let error = refused_and_untouched(test, bytes, |data| list(data).map(drop));
        assert!(matches!(error, ProfileError::Invalid(_)), "{error:?}");
        refused_and_untouched(test, bytes, |data| create(data, "New", None).map(drop));
    }
}

#[test]
fn a_file_with_a_bad_shape_is_an_error_and_never_overwritten() {
    for (test, text) in [
        ("no-profiles", r#"{"schema":1,"next_id":2,"profiles":[]}"#),
        (
            "duplicate-id",
            r#"{"schema":1,"next_id":3,"profiles":[{"id":"p1","name":"A","version":null},{"id":"p1","name":"B","version":null}]}"#,
        ),
        (
            "id-not-below-next",
            r#"{"schema":1,"next_id":2,"profiles":[{"id":"p2","name":"A","version":null}]}"#,
        ),
        (
            "bad-id",
            r#"{"schema":1,"next_id":2,"profiles":[{"id":"x1","name":"A","version":null}]}"#,
        ),
        (
            "bad-name",
            r#"{"schema":1,"next_id":2,"profiles":[{"id":"p1","name":"","version":null}]}"#,
        ),
        (
            "bad-version",
            r#"{"schema":1,"next_id":2,"profiles":[{"id":"p1","name":"A","version":"../x"}]}"#,
        ),
        (
            "unknown-field",
            r#"{"schema":1,"next_id":2,"profiles":[{"id":"p1","name":"A","version":null,"extra":1}]}"#,
        ),
        (
            "window-in-schema-1",
            r#"{"schema":1,"next_id":2,"profiles":[{"id":"p1","name":"A","version":null,"window":null}]}"#,
        ),
        (
            "unknown-field-2",
            r#"{"schema":2,"next_id":2,"profiles":[{"id":"p1","name":"A","version":null,"window":null,"extra":1}]}"#,
        ),
        (
            "unknown-store-field-2",
            r#"{"schema":2,"next_id":2,"extra":1,"profiles":[{"id":"p1","name":"A","version":null,"window":null}]}"#,
        ),
        (
            "unknown-window-field",
            r#"{"schema":2,"next_id":2,"profiles":[{"id":"p1","name":"A","version":null,"window":{"width":1600,"height":900,"x":0}}]}"#,
        ),
        (
            "window-too-small",
            r#"{"schema":2,"next_id":2,"profiles":[{"id":"p1","name":"A","version":null,"window":{"width":639,"height":900}}]}"#,
        ),
        (
            "window-half",
            r#"{"schema":2,"next_id":2,"profiles":[{"id":"p1","name":"A","version":null,"window":{"width":1600}}]}"#,
        ),
        ("old-schema", r#"{"schema":0,"next_id":2,"profiles":[]}"#),
        ("no-schema", r#"{"next_id":2,"profiles":[]}"#),
    ] {
        let error = refused_and_untouched(test, text.as_bytes(), |data| list(data).map(drop));
        assert!(
            matches!(error, ProfileError::Invalid(_)),
            "{test}: {error:?}"
        );
        refused_and_untouched(test, text.as_bytes(), |data| delete(data, "p1"));
    }
}

#[test]
fn a_newer_schema_is_an_error_and_never_overwritten() {
    let text = br#"{"schema":3,"profiles":"a shape this build does not know"}"#;
    let error = refused_and_untouched("newer", text, |data| list(data).map(drop));
    assert!(
        matches!(error, ProfileError::NewerSchema { schema: 3 }),
        "{error:?}"
    );
    refused_and_untouched("newer", text, |data| {
        set_version(data, "p1", "1.21.72.01").map(drop)
    });
    refused_and_untouched("newer", text, |data| {
        set_window(data, "p1", Some(size(1600, 900))).map(drop)
    });
}

#[test]
fn an_unreadable_file_is_an_error_and_never_overwritten() {
    let data = scratch("unreadable");
    let path = file(&data);
    fs::write(&path, ONE_PROFILE).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let listed = list(&data);
    let created = create(&data, "New", None);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let error = listed.unwrap_err();
    assert!(matches!(error, ProfileError::Read(_)), "{error:?}");
    assert!(matches!(created, Err(ProfileError::Read(_))), "{created:?}");
    assert_eq!(fs::read(&path).unwrap(), ONE_PROFILE.as_bytes());
    assert!(
        !error.to_string().contains(&*data.to_string_lossy()),
        "the message names a path: {error}"
    );
}

#[test]
fn an_unreadable_versions_folder_on_first_list_is_an_error_and_writes_nothing() {
    let data = scratch("versions-unreadable");
    install(&data, "1.21.72.01");
    let versions = paths::versions_dir(&data);
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o000)).unwrap();
    let result = list(&data);
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o755)).unwrap();
    let error = result.unwrap_err();
    assert!(matches!(error, ProfileError::Versions(_)), "{error:?}");
    let left: Vec<_> = fs::read_dir(&data)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, [paths::VERSIONS_DIR]);
}

#[test]
fn a_folder_in_place_of_the_file_is_an_error() {
    let data = scratch("folder");
    fs::create_dir(file(&data)).unwrap();
    let error = list(&data).unwrap_err();
    assert!(matches!(error, ProfileError::Read(_)), "{error:?}");
    assert!(file(&data).is_dir());
}

#[test]
fn a_linked_file_is_refused_and_its_target_never_overwritten() {
    let data = scratch("linked-file");
    let target = data.join("elsewhere.json");
    fs::write(&target, ONE_PROFILE).unwrap();
    symlink(&target, file(&data)).unwrap();
    let error = create(&data, "New", None).unwrap_err();
    assert!(matches!(error, ProfileError::LinkedFile), "{error:?}");
    assert!(error.to_string().contains("replace the link"), "{error}");
    assert_eq!(fs::read(&target).unwrap(), ONE_PROFILE.as_bytes());
    assert!(fs::symlink_metadata(file(&data)).unwrap().is_symlink());
}

#[test]
fn writes_go_to_a_temp_file_renamed_into_place() {
    let data = scratch("atomic");
    list(&data).unwrap();
    let before = fs::read(file(&data)).unwrap();
    // A second name for the old file: an in-place write would change it, a rename leaves it as it was.
    let old = data.join("old-link");
    fs::hard_link(file(&data), &old).unwrap();
    create(&data, "New", None).unwrap();
    assert_eq!(fs::read(&old).unwrap(), before);
    assert_ne!(
        fs::metadata(&old).unwrap().ino(),
        fs::metadata(file(&data)).unwrap().ino()
    );
    let mut left: Vec<String> = fs::read_dir(&data)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["old-link", PROFILES_FILE]);
}

#[test]
fn a_failed_write_leaves_the_file_as_it_was() {
    let data = scratch("write-fails");
    fs::write(file(&data), ONE_PROFILE).unwrap();
    fs::set_permissions(&data, fs::Permissions::from_mode(0o555)).unwrap();
    let result = create(&data, "New", None);
    fs::set_permissions(&data, fs::Permissions::from_mode(0o755)).unwrap();
    let error = result.unwrap_err();
    assert!(matches!(error, ProfileError::Write(_)), "{error:?}");
    assert_eq!(fs::read(file(&data)).unwrap(), ONE_PROFILE.as_bytes());
    assert_eq!(fs::read_dir(&data).unwrap().count(), 1);
}

#[test]
fn errors_hold_no_path() {
    let data = scratch("messages");
    fs::write(file(&data), b"{not json").unwrap();
    let errors = [
        list(&data).unwrap_err(),
        ProfileError::BadName,
        ProfileError::BadVersion,
        ProfileError::UnknownId { id: "p9".into() },
        ProfileError::LastProfile,
        ProfileError::LinkedFolder,
        ProfileError::LinkedFile,
        ProfileError::NewerSchema { schema: 3 },
    ];
    for error in errors {
        let text = error.to_string();
        assert!(!text.is_empty());
        assert!(!text.contains(&*data.to_string_lossy()), "{text}");
        assert!(!text.contains(PROFILES_FILE), "{text}");
    }
}

#[test]
fn a_profile_serialises_to_id_name_version_and_window() {
    let data = scratch("serialise");
    create(&data, "Survival", Some("1.21.72.01")).unwrap();
    assert_eq!(
        serde_json::to_value(list(&data).unwrap()).unwrap(),
        serde_json::json!([
            { "id": "p1", "name": "Default", "version": null, "window": null },
            { "id": "p2", "name": "Survival", "version": "1.21.72.01", "window": null },
        ])
    );
}
