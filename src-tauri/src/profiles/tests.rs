use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::paths;
use launcher_core::profiles::PROFILES_FILE;
use serde::Serialize;
use serde_json::{Value, json};

use super::{
    Sides, profiles_create_from, profiles_delete_from, profiles_list_from, profiles_rename_from,
    profiles_set_version_from, profiles_set_window_from,
};
use crate::ipc::ErrorKind;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-app-profiles-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A version folder as an extraction leaves it, with empty stand-ins for the two files the listing checks.
fn install(data_dir: &Path, name: &str) {
    let folder = paths::versions_dir(data_dir).join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
}

fn run<T>(work: impl Future<Output = Result<T, ErrorKind>>) -> Result<T, ErrorKind> {
    tauri::async_runtime::block_on(work)
}

fn value(result: Result<impl Serialize, ErrorKind>) -> Value {
    match result {
        Ok(output) => serde_json::to_value(output).unwrap(),
        Err(kind) => json!({ "error": kind }),
    }
}

fn name(text: &str) -> String {
    text.to_owned()
}

/// The `window` argument as Tauri reads it from the UI's JSON.
fn window(json: Value) -> Option<Sides> {
    serde_json::from_value(json).unwrap()
}

#[test]
fn the_first_list_is_the_default_profile_with_the_newest_installed_version() {
    let dir = scratch("first");
    install(&dir, "1.21.9.0");
    install(&dir, "1.21.72.01");
    assert_eq!(
        value(run(profiles_list_from(dir.clone()))),
        json!([{"id": "p1", "name": "Default", "version": "1.21.72.01", "window": null}])
    );
    assert!(dir.join(PROFILES_FILE).is_file());
}

#[test]
fn a_profile_without_a_version_has_null() {
    let dir = scratch("null-version");
    assert_eq!(
        value(run(profiles_list_from(dir.clone()))),
        json!([{"id": "p1", "name": "Default", "version": null, "window": null}])
    );
    assert_eq!(
        value(run(profiles_create_from(
            dir.clone(),
            name("Survival"),
            None
        ))),
        json!({"id": "p2", "name": "Survival", "version": null, "window": null})
    );
}

#[test]
fn create_rename_set_version_and_delete_return_the_profile_or_null() {
    let dir = scratch("each");
    assert_eq!(
        value(run(profiles_create_from(
            dir.clone(),
            name("  Creative  "),
            Some(name("1.21.70.03")),
        ))),
        json!({"id": "p2", "name": "Creative", "version": "1.21.70.03", "window": null})
    );
    assert_eq!(
        value(run(profiles_rename_from(
            dir.clone(),
            name("p2"),
            name("Build")
        ))),
        json!({"id": "p2", "name": "Build", "version": "1.21.70.03", "window": null})
    );
    assert_eq!(
        value(run(profiles_set_version_from(
            dir.clone(),
            name("p2"),
            name("1.21.72.01"),
        ))),
        json!({"id": "p2", "name": "Build", "version": "1.21.72.01", "window": null})
    );
    assert_eq!(
        value(run(profiles_delete_from(dir.clone(), name("p1")))),
        Value::Null
    );
    assert_eq!(
        value(run(profiles_list_from(dir.clone()))),
        json!([{"id": "p2", "name": "Build", "version": "1.21.72.01", "window": null}])
    );
}

#[test]
fn a_saved_window_size_is_in_the_list_and_null_clears_it() {
    let dir = scratch("window");
    run(profiles_create_from(dir.clone(), name("Wide"), None)).unwrap();
    let wide = json!({
        "id": "p2",
        "name": "Wide",
        "version": null,
        "window": {"width": 1600, "height": 900},
    });
    assert_eq!(
        value(run(profiles_set_window_from(
            dir.clone(),
            name("p2"),
            window(json!({"width": 1600, "height": 900})),
        ))),
        wide
    );
    let default = json!({"id": "p1", "name": "Default", "version": null, "window": null});
    assert_eq!(
        value(run(profiles_list_from(dir.clone()))),
        json!([default, wide])
    );

    let cleared = json!({"id": "p2", "name": "Wide", "version": null, "window": null});
    assert_eq!(
        value(run(profiles_set_window_from(
            dir.clone(),
            name("p2"),
            window(Value::Null),
        ))),
        cleared
    );
    assert_eq!(
        value(run(profiles_list_from(dir.clone()))),
        json!([default, cleared])
    );
}

#[test]
fn a_window_size_outside_the_limits_is_bad_window_size_and_changes_nothing() {
    let dir = scratch("bad-window");
    let saved = run(profiles_set_window_from(
        dir.clone(),
        name("p1"),
        window(json!({"width": 640, "height": 360})),
    ));
    assert!(saved.is_ok(), "{saved:?}");
    // The last width is 640 when cut to 32 bits.
    for (width, height) in [
        (639, 360),
        (640, 359),
        (7681, 4320),
        (7680, 4321),
        (0, 0),
        (-640, 360),
        (4_294_967_936_i64, 360),
    ] {
        assert_eq!(
            value(run(profiles_set_window_from(
                dir.clone(),
                name("p1"),
                window(json!({"width": width, "height": height})),
            ))),
            json!({"error": "bad_window_size"}),
            "{width}x{height}"
        );
    }
    assert_eq!(
        value(run(profiles_list_from(dir.clone())))[0]["window"],
        json!({"width": 640, "height": 360})
    );
}

#[test]
fn a_bad_profile_name_is_bad_profile_name() {
    let dir = scratch("bad-profile-name");
    let long = "x".repeat(41);
    for bad in ["", "   ", long.as_str(), "a\u{202e}b"] {
        assert_eq!(
            run(profiles_create_from(dir.clone(), name(bad), None)).unwrap_err(),
            ErrorKind::BadProfileName,
            "{bad:?}"
        );
        assert_eq!(
            run(profiles_rename_from(dir.clone(), name("p1"), name(bad))).unwrap_err(),
            ErrorKind::BadProfileName,
            "{bad:?}"
        );
    }
}

#[test]
fn a_bad_version_name_is_bad_name() {
    let dir = scratch("bad-version");
    for bad in ["", "..", "../1.0", "a/b"] {
        assert_eq!(
            run(profiles_create_from(
                dir.clone(),
                name("Ok"),
                Some(name(bad))
            ))
            .unwrap_err(),
            ErrorKind::BadName,
            "{bad:?}"
        );
        assert_eq!(
            run(profiles_set_version_from(
                dir.clone(),
                name("p1"),
                name(bad)
            ))
            .unwrap_err(),
            ErrorKind::BadName,
            "{bad:?}"
        );
    }
}

#[test]
fn an_id_no_profile_has_is_unknown_profile() {
    let dir = scratch("unknown");
    run(profiles_list_from(dir.clone())).unwrap();
    assert_eq!(
        run(profiles_rename_from(dir.clone(), name("p9"), name("New"))).unwrap_err(),
        ErrorKind::UnknownProfile
    );
    assert_eq!(
        run(profiles_set_version_from(
            dir.clone(),
            name("p9"),
            name("1.21.72.01")
        ))
        .unwrap_err(),
        ErrorKind::UnknownProfile
    );
    for size in [json!({"width": 1600, "height": 900}), Value::Null] {
        assert_eq!(
            run(profiles_set_window_from(
                dir.clone(),
                name("p9"),
                window(size)
            ))
            .unwrap_err(),
            ErrorKind::UnknownProfile
        );
    }
    assert_eq!(
        run(profiles_delete_from(dir.clone(), name("p9"))).unwrap_err(),
        ErrorKind::UnknownProfile
    );
}

#[test]
fn the_last_profile_is_last_profile_and_stays() {
    let dir = scratch("last");
    assert_eq!(
        run(profiles_delete_from(dir.clone(), name("p1"))).unwrap_err(),
        ErrorKind::LastProfile
    );
    assert_eq!(
        value(run(profiles_list_from(dir.clone()))),
        json!([{"id": "p1", "name": "Default", "version": null, "window": null}])
    );
}

#[test]
fn an_invalid_or_newer_file_is_unusable_and_left_as_it_is() {
    for (test, text) in [
        ("garbage", "not json"),
        (
            "newer",
            r#"{"schema":3,"next_id":2,"profiles":[{"id":"p1","name":"Default","version":null}]}"#,
        ),
    ] {
        let dir = scratch(test);
        fs::write(dir.join(PROFILES_FILE), text).unwrap();
        assert_eq!(
            run(profiles_list_from(dir.clone())).unwrap_err(),
            ErrorKind::Unusable,
            "{test}"
        );
        assert_eq!(
            run(profiles_create_from(dir.clone(), name("New"), None)).unwrap_err(),
            ErrorKind::Unusable,
            "{test}"
        );
        assert_eq!(fs::read_to_string(dir.join(PROFILES_FILE)).unwrap(), text);
    }
}

#[test]
fn an_unreadable_or_linked_file_is_disk() {
    let dir = scratch("unreadable");
    run(profiles_list_from(dir.clone())).unwrap();
    let file = dir.join(PROFILES_FILE);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let result = run(profiles_list_from(dir.clone()));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(result.unwrap_err(), ErrorKind::Disk);

    let linked = scratch("linked");
    symlink(&file, linked.join(PROFILES_FILE)).unwrap();
    assert_eq!(
        run(profiles_list_from(linked.clone())).unwrap_err(),
        ErrorKind::Disk
    );
    assert_eq!(
        run(profiles_set_window_from(
            linked,
            name("p1"),
            window(json!({"width": 1600, "height": 900})),
        ))
        .unwrap_err(),
        ErrorKind::Disk
    );
}

#[test]
fn no_output_or_error_holds_the_data_folders_path() {
    let dir = scratch("no-path");
    install(&dir, "1.21.72.01");
    let mut seen = vec![
        value(run(profiles_list_from(dir.clone()))),
        value(run(profiles_create_from(
            dir.clone(),
            name("Second"),
            Some(name("1.21.72.01")),
        ))),
        value(run(profiles_rename_from(
            dir.clone(),
            name("p2"),
            name("Renamed"),
        ))),
        value(run(profiles_set_version_from(
            dir.clone(),
            name("p2"),
            name("1.21.70.03"),
        ))),
        value(run(profiles_set_window_from(
            dir.clone(),
            name("p2"),
            window(json!({"width": 1600, "height": 900})),
        ))),
        value(run(profiles_set_window_from(
            dir.clone(),
            name("p2"),
            window(json!({"width": 1, "height": 1})),
        ))),
        value(run(profiles_delete_from(dir.clone(), name("p2")))),
        value(run(profiles_create_from(dir.clone(), name(""), None))),
        value(run(profiles_create_from(
            dir.clone(),
            name("Ok"),
            Some(name("../x")),
        ))),
        value(run(profiles_rename_from(
            dir.clone(),
            name("p9"),
            name("New"),
        ))),
        value(run(profiles_delete_from(dir.clone(), name("p1")))),
    ];
    fs::write(dir.join(PROFILES_FILE), "not json").unwrap();
    seen.push(value(run(profiles_list_from(dir.clone()))));
    let linked = scratch("no-path-linked");
    symlink(dir.join(PROFILES_FILE), linked.join(PROFILES_FILE)).unwrap();
    seen.push(value(run(profiles_list_from(linked.clone()))));

    let folder = dir.to_string_lossy().into_owned();
    for output in seen {
        let text = output.to_string();
        assert!(
            !text.contains(&folder),
            "the data folder reached the UI: {text}"
        );
        assert!(!text.contains('/'), "a path reached the UI: {text}");
    }
}
