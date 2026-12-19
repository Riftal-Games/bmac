use std::os::unix::fs::{PermissionsExt, symlink};

use std::path::PathBuf;

use super::*;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-installed-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A version folder as `apk::extract` leaves it, with empty stand-ins for the two files.
fn complete(versions: &Path, name: &str) -> PathBuf {
    let folder = versions.join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
    folder
}

fn names(data_dir: &Path) -> Vec<String> {
    list(data_dir)
        .unwrap()
        .iter()
        .map(|version| version.name().to_owned())
        .collect()
}

#[test]
fn a_complete_version_folder_is_listed_by_name() {
    let data = scratch("complete");
    complete(&paths::versions_dir(&data), "1.21.72.01");
    assert_eq!(names(&data), ["1.21.72.01"]);
}

#[test]
fn incomplete_and_foreign_entries_are_skipped() {
    let data = scratch("skipped");
    let versions = paths::versions_dir(&data);
    complete(&versions, "1.21.72.01");

    let no_manifest = complete(&versions, "1.21.70.03");
    fs::remove_file(no_manifest.join(MANIFEST_ENTRY)).unwrap();
    let no_library = complete(&versions, "1.21.60.10");
    fs::remove_file(no_library.join(GAME_LIBRARY)).unwrap();
    let library_is_folder = complete(&versions, "1.21.50.07");
    fs::remove_file(library_is_folder.join(GAME_LIBRARY)).unwrap();
    fs::create_dir(library_is_folder.join(GAME_LIBRARY)).unwrap();

    complete(&versions, ".extract-1.21.80.3-4321-0");
    let elsewhere = complete(&data, "elsewhere");
    symlink(&elsewhere, versions.join("1.21.80.3")).unwrap();
    fs::write(versions.join("1.21.90.1"), b"").unwrap();
    complete(&versions, "1.21 90");
    complete(&versions, "-1.21.90.2");
    complete(&versions, &"1".repeat(65));

    assert_eq!(names(&data), ["1.21.72.01"]);
}

#[test]
fn a_missing_data_or_versions_folder_lists_nothing() {
    let data = scratch("missing");
    assert!(names(&data).is_empty());
    assert!(names(&data.join("absent")).is_empty());
}

#[test]
fn a_linked_data_or_versions_folder_lists_nothing() {
    let real = scratch("linked-real");
    complete(&paths::versions_dir(&real), "1.21.72.01");
    assert_eq!(names(&real), ["1.21.72.01"]);

    let linked_data = scratch("linked-data").join("data");
    symlink(&real, &linked_data).unwrap();
    assert!(names(&linked_data).is_empty());

    let data = scratch("linked-versions");
    symlink(paths::versions_dir(&real), paths::versions_dir(&data)).unwrap();
    assert!(names(&data).is_empty());
}

#[test]
fn versions_are_newest_first_by_numeric_parts() {
    let data = scratch("order");
    let versions = paths::versions_dir(&data);
    for name in ["1.21.9.0", "1.21.100.1", "1.21.72.01", "1.20.81.01"] {
        complete(&versions, name);
    }
    assert_eq!(
        names(&data),
        ["1.21.100.1", "1.21.72.01", "1.21.9.0", "1.20.81.01"]
    );
}

#[test]
fn names_that_tie_numerically_still_have_one_order() {
    let data = scratch("ties");
    let versions = paths::versions_dir(&data);
    for name in ["1.21.72.1", "1.21.72.01", "1.21.72.beta", "1.21.72.x"] {
        complete(&versions, name);
    }
    assert_eq!(
        names(&data),
        ["1.21.72.1", "1.21.72.01", "1.21.72.x", "1.21.72.beta"]
    );
}

#[test]
fn an_unreadable_versions_folder_is_an_error() {
    let data = scratch("unreadable");
    let versions = paths::versions_dir(&data);
    complete(&versions, "1.21.72.01");
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o000)).unwrap();
    let result = list(&data);
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o755)).unwrap();
    let error = result.unwrap_err();
    assert!(matches!(error, InstalledError::Read(_)), "{error:?}");
    assert!(
        !error.to_string().contains(&*data.to_string_lossy()),
        "the message names a path: {error}"
    );
}

#[test]
fn a_version_serialises_to_its_name_only() {
    let data = scratch("serialise");
    complete(&paths::versions_dir(&data), "1.21.72.01");
    assert_eq!(
        serde_json::to_value(list(&data).unwrap()).unwrap(),
        serde_json::json!([{ "name": "1.21.72.01" }])
    );
}

#[test]
fn the_completeness_rule_needs_a_real_folder_with_both_files() {
    let data = scratch("rule");
    let versions = paths::versions_dir(&data);
    assert!(is_complete(&complete(&versions, "1.0")));

    let no_manifest = complete(&versions, "2.0");
    fs::remove_file(no_manifest.join(MANIFEST_ENTRY)).unwrap();
    let no_library = complete(&versions, "3.0");
    fs::remove_file(no_library.join(GAME_LIBRARY)).unwrap();
    let linked = versions.join("4.0");
    symlink(versions.join("1.0"), &linked).unwrap();
    let file = versions.join("5.0");
    fs::write(&file, b"").unwrap();

    for folder in [no_manifest, no_library, linked, file, versions.join("6.0")] {
        assert!(!is_complete(&folder), "{folder:?}");
    }
}
