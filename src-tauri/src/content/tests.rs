use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use launcher_core::content;
use launcher_core::paths;
use launcher_core::profiles::{self, PROFILES_FILE};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::content_worlds_from;
use crate::ipc::ErrorKind;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-app-content-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A data folder whose profiles file holds `p1` and `p2`.
fn data_with_profiles(test: &str) -> PathBuf {
    let data = scratch(test);
    profiles::create(&data, "Survival", None).unwrap();
    data
}

fn worlds_dir(data: &Path, profile: &str) -> PathBuf {
    paths::profile_data_dir(data, profile).join("games/com.mojang/minecraftWorlds")
}

/// A world folder `id` in `profile`'s worlds folder, named `name`, last played `played` seconds after 1970
/// when given.
fn world(data: &Path, profile: &str, id: &str, name: &str, played: Option<u64>) -> PathBuf {
    let folder = worlds_dir(data, profile).join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("levelname.txt"), name).unwrap();
    if let Some(secs) = played {
        File::create(folder.join("level.dat"))
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }
    folder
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

fn id(text: &str) -> String {
    text.to_owned()
}

/// `value` with each object key's `snake_case` turned into `camelCase`.
fn camel_keys(value: Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.into_iter().map(camel_keys).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(key, field)| {
                    let mut parts = key.split('_');
                    let mut camel = parts.next().unwrap_or_default().to_owned();
                    for part in parts {
                        let mut chars = part.chars();
                        camel.extend(chars.next().map(|c| c.to_ascii_uppercase()));
                        camel.push_str(chars.as_str());
                    }
                    (camel, camel_keys(field))
                })
                .collect::<Map<_, _>>(),
        ),
        other => other,
    }
}

#[test]
fn worlds_list_newest_first_with_camel_case_keys() {
    let data = data_with_profiles("list");
    let old = world(&data, "p2", "aaa=", "Old Farm", Some(1_700_000_000));
    world(&data, "p2", "bbb=", "New Build", Some(1_800_000_000));
    world(&data, "p2", "ccc=", "Never Played", None);
    fs::write(old.join("world_icon.jpeg"), b"").unwrap();
    assert_eq!(
        value(run(content_worlds_from(data.clone(), id("p2")))),
        json!([
            {"id": "bbb=", "name": "New Build", "lastPlayed": 1_800_000_000, "hasIcon": false},
            {"id": "aaa=", "name": "Old Farm", "lastPlayed": 1_700_000_000, "hasIcon": true},
            {"id": "ccc=", "name": "Never Played", "lastPlayed": null, "hasIcon": false},
        ])
    );
}

#[test]
fn the_list_is_the_clis_json_list_with_camel_case_keys() {
    let data = data_with_profiles("same-as-cli");
    let icon = world(&data, "p2", "w1", "§aGreen §lHill", Some(1_750_000_000));
    fs::write(icon.join("world_icon.jpeg"), b"").unwrap();
    world(&data, "p2", "w2", "", None);
    world(&data, "p2", "w3", "Third\nline two", Some(1_760_000_000));
    let cli = serde_json::to_value(content::worlds(&data, "p2").unwrap()).unwrap();
    let app = value(run(content_worlds_from(data.clone(), id("p2"))));
    assert_eq!(app.as_array().map(Vec::len), Some(3), "{app}");
    assert_eq!(app, camel_keys(cli));
}

#[test]
fn a_profile_that_never_ran_has_no_worlds_and_gains_no_folders() {
    let data = data_with_profiles("never-ran");
    assert_eq!(
        value(run(content_worlds_from(data.clone(), id("p1")))),
        json!([])
    );
    assert!(!data.join(paths::PROFILE_DATA_DIR).exists());
}

#[test]
fn an_id_no_profile_has_is_unknown_profile() {
    let data = data_with_profiles("unknown");
    world(&data, "p9", "w1", "Orphan", None);
    assert_eq!(
        run(content_worlds_from(data.clone(), id("p9"))).unwrap_err(),
        ErrorKind::UnknownProfile
    );
    let empty = scratch("unknown-no-file");
    assert_eq!(
        run(content_worlds_from(empty.clone(), id("p1"))).unwrap_err(),
        ErrorKind::UnknownProfile
    );
    assert!(!empty.join(PROFILES_FILE).exists());
}

#[test]
fn a_linked_folder_or_a_failed_read_is_disk() {
    let data = data_with_profiles("linked");
    let elsewhere = scratch("linked-target");
    fs::create_dir_all(paths::profile_data_dir(&data, "p2")).unwrap();
    symlink(
        &elsewhere,
        paths::profile_data_dir(&data, "p2").join("games"),
    )
    .unwrap();
    assert_eq!(
        run(content_worlds_from(data.clone(), id("p2"))).unwrap_err(),
        ErrorKind::Disk
    );

    let data = data_with_profiles("unreadable-worlds");
    world(&data, "p2", "w1", "Locked", None);
    let folder = worlds_dir(&data, "p2");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    let result = run(content_worlds_from(data.clone(), id("p2")));
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(result.unwrap_err(), ErrorKind::Disk);
}

#[test]
fn a_profiles_file_bmac_cannot_use_is_unusable() {
    for (test, text) in [
        ("garbage", "not json"),
        (
            "newer",
            r#"{"schema":2,"next_id":2,"profiles":[{"id":"p1","name":"Default","version":null}]}"#,
        ),
    ] {
        let data = scratch(test);
        fs::write(data.join(PROFILES_FILE), text).unwrap();
        assert_eq!(
            run(content_worlds_from(data.clone(), id("p1"))).unwrap_err(),
            ErrorKind::Unusable,
            "{test}"
        );
        assert_eq!(fs::read_to_string(data.join(PROFILES_FILE)).unwrap(), text);
    }
}

#[test]
fn a_profiles_file_the_system_will_not_open_is_disk() {
    let data = data_with_profiles("locked-profiles");
    let file = data.join(PROFILES_FILE);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let result = run(content_worlds_from(data.clone(), id("p2")));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(result.unwrap_err(), ErrorKind::Disk);
}

#[test]
fn no_output_or_error_holds_the_data_folders_path() {
    let data = data_with_profiles("no-path");
    world(&data, "p2", "w1", "Hill", Some(1_750_000_000));
    world(&data, "p2", "w2", "Plain", None);
    let mut seen = vec![
        value(run(content_worlds_from(data.clone(), id("p2")))),
        value(run(content_worlds_from(data.clone(), id("p1")))),
        value(run(content_worlds_from(data.clone(), id("p9")))),
    ];

    let linked = data_with_profiles("no-path-linked");
    fs::create_dir_all(linked.join(paths::PROFILE_DATA_DIR)).unwrap();
    symlink(&data, paths::profile_data_dir(&linked, "p2")).unwrap();
    seen.push(value(run(content_worlds_from(linked.clone(), id("p2")))));

    let locked = data_with_profiles("no-path-locked");
    world(&locked, "p2", "w1", "Locked", None);
    let worlds = worlds_dir(&locked, "p2");
    fs::set_permissions(&worlds, fs::Permissions::from_mode(0o000)).unwrap();
    seen.push(value(run(content_worlds_from(locked.clone(), id("p2")))));
    fs::set_permissions(&worlds, fs::Permissions::from_mode(0o755)).unwrap();

    let garbage = scratch("no-path-garbage");
    fs::write(garbage.join(PROFILES_FILE), "not json").unwrap();
    seen.push(value(run(content_worlds_from(garbage.clone(), id("p1")))));

    for (data_dir, output) in [&data, &data, &data, &linked, &locked, &garbage]
        .into_iter()
        .zip(&seen)
    {
        let text = output.to_string();
        let dir = data_dir.to_string_lossy();
        assert!(
            !text.contains(dir.as_ref()),
            "the data folder reached the UI: {text}"
        );
        assert!(!text.contains('/'), "a path reached the UI: {text}");
    }
}
