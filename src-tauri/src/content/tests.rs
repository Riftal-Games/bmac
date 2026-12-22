use std::collections::BTreeMap;
use std::fs::{self, File};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use launcher_core::content;
use launcher_core::content::fixture::{FakeGame, pack_zip, world_zip, zip};
use launcher_core::launch;
use launcher_core::paths;
use launcher_core::profiles::{self, PROFILES_FILE};
use serde::Serialize;
use serde_json::{Map, Value, json};
use tauri::{DragDropEvent, PhysicalPosition, WindowEvent};

use super::dropped::Dropped;
use super::{
    content_delete_from, content_icon_from, content_import_dropped_from, content_import_from,
    content_packs_from, content_worlds_from,
};
use crate::ipc::{ErrorKind, MAIN_WINDOW};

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

/// A pack folder `id` in `folder`, `resource_packs` or `behavior_packs`, of `profile`, with this manifest when given.
fn pack(data: &Path, profile: &str, folder: &str, id: &str, manifest: Option<Value>) -> PathBuf {
    let pack = paths::profile_data_dir(data, profile)
        .join("games/com.mojang")
        .join(folder)
        .join(id);
    fs::create_dir_all(&pack).unwrap();
    if let Some(manifest) = manifest {
        fs::write(pack.join("manifest.json"), manifest.to_string()).unwrap();
    }
    pack
}

fn manifest(name: &str) -> Value {
    json!({"header": {
        "name": name,
        "uuid": "11111111-2222-3333-4444-555555555555",
        "version": [1, 2, 3],
    }})
}

fn icon_of(
    data: &Path,
    profile: &str,
    kind: &str,
    item: &str,
) -> Result<Option<String>, ErrorKind> {
    run(content_icon_from(
        data.to_owned(),
        id(profile),
        id(kind),
        id(item),
    ))
}

/// The first bytes of a JPEG and of a PNG, enough for launcher-core's format check, and their data URLs.
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0";
const JPEG_URL: &str = "data:image/jpeg;base64,/9j/4A==";
const PNG: &[u8] = b"\x89PNG\r\n\x1A\n";
const PNG_URL: &str = "data:image/png;base64,iVBORw0KGgo=";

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

#[test]
fn packs_of_both_kinds_list_by_name_without_their_uuid() {
    let data = data_with_profiles("packs");
    let stone = pack(&data, "p2", "resource_packs", "rp", Some(manifest("Stone")));
    fs::write(stone.join("pack_icon.png"), PNG).unwrap();
    pack(&data, "p2", "behavior_packs", "bp", Some(manifest("Mobs")));
    pack(&data, "p2", "behavior_packs", "plain", None);
    let app = value(run(content_packs_from(data.clone(), id("p2"))));
    assert_eq!(
        app,
        json!([
            {"kind": "behavior_pack", "id": "bp", "name": "Mobs", "version": "1.2.3", "hasIcon": false},
            {"kind": "resource_pack", "id": "rp", "name": "Stone", "version": "1.2.3", "hasIcon": true},
            {"kind": "behavior_pack", "id": "plain", "name": "plain", "version": null, "hasIcon": false},
        ])
    );
    let mut cli = serde_json::to_value(content::packs(&data, "p2").unwrap()).unwrap();
    for pack in cli.as_array_mut().unwrap() {
        assert!(pack.as_object_mut().unwrap().remove("uuid").is_some());
    }
    assert_eq!(app, camel_keys(cli));
}

#[test]
fn packs_of_a_profile_that_never_ran_are_none_and_of_no_profile_an_error() {
    let data = data_with_profiles("packs-none");
    assert_eq!(
        value(run(content_packs_from(data.clone(), id("p1")))),
        json!([])
    );
    assert!(!data.join(paths::PROFILE_DATA_DIR).exists());
    assert_eq!(
        run(content_packs_from(data.clone(), id("p9"))).unwrap_err(),
        ErrorKind::UnknownProfile
    );
}

#[test]
fn an_icon_is_a_data_url_from_its_own_kinds_folder() {
    let data = data_with_profiles("icon");
    let folder = world(&data, "p2", "same", "Hill", None);
    fs::write(folder.join("world_icon.jpeg"), JPEG).unwrap();
    let folder = pack(&data, "p2", "resource_packs", "same", None);
    fs::write(folder.join("pack_icon.png"), PNG).unwrap();
    pack(&data, "p2", "behavior_packs", "same", None);
    for (kind, url) in [
        ("world", Some(JPEG_URL)),
        ("resource_pack", Some(PNG_URL)),
        ("behavior_pack", None),
    ] {
        assert_eq!(
            icon_of(&data, "p2", kind, "same").unwrap().as_deref(),
            url,
            "{kind}"
        );
    }
}

#[test]
fn an_icon_that_is_not_a_picture_is_null() {
    let data = data_with_profiles("icon-odd");
    let folder = world(&data, "p2", "w1", "Hill", None);
    fs::write(folder.join("world_icon.jpeg"), "not a picture").unwrap();
    assert_eq!(value(icon_of(&data, "p2", "world", "w1")), json!(null));
}

#[test]
fn an_unknown_kind_or_id_is_unknown_item() {
    let data = data_with_profiles("icon-unknown");
    let folder = world(&data, "p2", "w1", "Hill", None);
    fs::write(folder.join("world_icon.jpeg"), JPEG).unwrap();
    for (kind, item) in [
        ("World", "w1"),
        ("skin_pack", "w1"),
        ("", "w1"),
        ("world", "w9"),
        ("world", "../minecraftWorlds/w1"),
        ("resource_pack", "w1"),
    ] {
        assert_eq!(
            value(icon_of(&data, "p2", kind, item)),
            json!({"error": "unknown_item"}),
            "{kind:?} {item:?}"
        );
    }
    assert_eq!(
        icon_of(&data, "p9", "world", "w1").unwrap_err(),
        ErrorKind::UnknownProfile
    );
}

#[test]
fn no_pack_or_icon_output_or_error_holds_the_data_folders_path() {
    let data = data_with_profiles("no-path-packs");
    let folder = pack(&data, "p2", "resource_packs", "rp", Some(manifest("Stone")));
    fs::write(folder.join("pack_icon.png"), PNG).unwrap();
    pack(&data, "p2", "behavior_packs", "plain", None);

    let linked = data_with_profiles("no-path-packs-linked");
    fs::create_dir_all(linked.join(paths::PROFILE_DATA_DIR)).unwrap();
    symlink(&data, paths::profile_data_dir(&linked, "p2")).unwrap();

    let icon = value(icon_of(&data, "p2", "resource_pack", "rp"));
    assert_eq!(icon, json!(PNG_URL));
    for output in [
        value(run(content_packs_from(data.clone(), id("p2")))),
        value(run(content_packs_from(data.clone(), id("p9")))),
        value(run(content_packs_from(linked.clone(), id("p2")))),
        value(icon_of(&data, "p2", "resource_pack", "r9")),
        value(icon_of(&data, "p9", "resource_pack", "rp")),
        value(icon_of(&linked, "p2", "resource_pack", "rp")),
    ] {
        let text = output.to_string();
        assert!(!text.contains('/'), "a path reached the UI: {text}");
    }
    assert_eq!(
        value(icon_of(&linked, "p2", "resource_pack", "rp")),
        json!({"error": "disk"})
    );
}

/// A file `name` holding `bytes`, in a folder outside `data`.
fn picked(test: &str, name: &str, bytes: &[u8]) -> PathBuf {
    let folder = std::env::temp_dir()
        .join(format!("bmac-app-content-{}", std::process::id()))
        .join(format!("{test}-picked"));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(name);
    fs::write(&file, bytes).unwrap();
    file
}

fn import(data: &Path, profile: &str, files: &[PathBuf]) -> Value {
    value(run(content_import_from(
        data.to_owned(),
        id(profile),
        files.to_vec(),
    )))
}

const STONE: &str = "11111111-2222-4333-8444-555555555555";
const MOBS: &str = "66666666-7777-4888-9999-000000000000";

#[test]
fn each_picked_file_is_imported_and_a_failed_one_does_not_stop_the_rest() {
    let test = "import-many";
    let data = data_with_profiles(test);
    let files = [
        picked(test, "hill.mcworld", &world_zip("", "Green Hill")),
        picked(test, "notes.mcworld", b"not a zip"),
        picked(
            test,
            "skin.mcpack",
            &pack_zip("", "Skin", STONE, "skin_pack"),
        ),
        picked(
            test,
            "stone.mcpack",
            &pack_zip("Stone/", "Stone", STONE, "resources"),
        ),
        picked(test, "gone.mcworld", b"").with_file_name("none.mcworld"),
        picked(test, "mobs.MCPACK", &pack_zip("", "Mobs", MOBS, "data")),
    ];
    let shown = import(&data, "p2", &files);
    let added = shown["added"].as_array().unwrap();
    let kinds_and_names: Vec<(&str, &str)> = added
        .iter()
        .map(|item| {
            (
                item["kind"].as_str().unwrap(),
                item["name"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        kinds_and_names,
        [
            ("world", "Green Hill"),
            ("resource_pack", "Stone"),
            ("behavior_pack", "Mobs"),
        ]
    );
    assert_eq!(
        shown["failures"],
        json!(["not_content", "unsupported_content", "disk"])
    );
    assert_eq!(shown.as_object().unwrap().len(), 2, "{shown}");
    for item in added {
        assert_eq!(item.as_object().unwrap().len(), 3, "{item}");
    }

    let worlds = value(run(content_worlds_from(data.clone(), id("p2"))));
    assert_eq!(worlds.as_array().map(Vec::len), Some(1), "{worlds}");
    assert_eq!(worlds[0]["id"], added[0]["id"]);
    let packs = value(run(content_packs_from(data.clone(), id("p2"))));
    let ids: Vec<&Value> = packs.as_array().unwrap().iter().map(|p| &p["id"]).collect();
    assert_eq!(ids, [&added[2]["id"], &added[1]["id"]]);
    assert_eq!(
        value(run(content_worlds_from(data.clone(), id("p1")))),
        json!([])
    );
}

#[test]
fn an_add_on_adds_each_pack_in_it_or_fails_as_one_file() {
    let test = "import-add-on";
    let data = data_with_profiles(test);
    let stone = pack_zip("", "Stone", STONE, "resources");
    let mobs = pack_zip("", "Mobs", MOBS, "data");
    let both = zip(&[("a.mcpack", &stone), ("b.mcpack", &mobs)]);
    let twice = zip(&[("a.mcpack", &stone), ("b.mcpack", &stone)]);
    let files = [
        picked(test, "twice.mcaddon", &twice),
        picked(test, "both.mcaddon", &both),
    ];
    let shown = import(&data, "p2", &files);
    assert_eq!(shown["failures"], json!(["not_content"]));
    let packs = value(run(content_packs_from(data.clone(), id("p2"))));
    let listed = |items: &Value| -> Vec<Value> {
        let items = items.as_array().unwrap().iter();
        items
            .map(|item| json!([item["name"], item["kind"], item["id"]]))
            .collect()
    };
    let mut added = listed(&shown["added"]);
    added.reverse();
    assert_eq!(added, listed(&packs), "{shown}");
    assert_eq!(added[0][0], "Mobs");
    assert_eq!(added[1][0], "Stone");
    assert_eq!(added.len(), 2);
}

#[test]
fn an_import_into_no_profile_fails_for_every_file_and_makes_no_folder() {
    let test = "import-unknown";
    let data = data_with_profiles(test);
    let file = picked(test, "hill.mcworld", &world_zip("", "Hill"));
    assert_eq!(
        import(&data, "p9", &[file.clone(), file]),
        json!({"added": [], "failures": ["unknown_profile", "unknown_profile"]})
    );
    assert!(!data.join(paths::PROFILE_DATA_DIR).exists());
}

#[test]
fn an_import_while_the_profiles_game_runs_is_playing() {
    let test = "import-playing";
    let data = data_with_profiles(test);
    let file = picked(test, "hill.mcworld", &world_zip("", "Hill"));
    let game = FakeGame::start(&data, "p2");
    assert_eq!(
        import(&data, "p2", std::slice::from_ref(&file)),
        json!({"added": [], "failures": ["playing"]})
    );
    drop(game);
    assert!(!worlds_dir(&data, "p2").exists());
}

#[test]
fn an_import_into_a_folder_bmac_cannot_write_is_folder_unwritable() {
    let test = "import-locked";
    let data = data_with_profiles(test);
    let file = picked(test, "hill.mcworld", &world_zip("", "Hill"));
    let folder = paths::profile_data_dir(&data, "p2");
    fs::create_dir_all(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
    let shown = import(&data, "p2", &[file]);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        shown,
        json!({"added": [], "failures": ["folder_unwritable"]})
    );
}

#[test]
fn no_import_output_holds_a_path_or_a_picked_files_name() {
    let test = "import-no-path";
    let data = data_with_profiles(test);
    let files = [
        picked(test, "picked-one.mcworld", &world_zip("", "Hill")),
        picked(test, "picked-two.mcworld", b"not a zip"),
        picked(test, "picked-three.txt", b"text"),
        picked(test, "picked-four.mcworld", b"").with_file_name("picked-none.mcworld"),
        // The names inside are empty, so the item is named after its new folder and not after the file.
        picked(test, "picked-five.mcworld", &world_zip("", "")),
    ];
    let linked = data_with_profiles("import-no-path-linked");
    fs::create_dir_all(linked.join(paths::PROFILE_DATA_DIR)).unwrap();
    symlink(&data, paths::profile_data_dir(&linked, "p2")).unwrap();
    for (data, added, failed) in [(&data, 2, 3), (&linked, 0, 5)] {
        let shown = import(data, "p2", &files);
        assert_eq!(shown["added"].as_array().map(Vec::len), Some(added));
        assert_eq!(shown["failures"].as_array().map(Vec::len), Some(failed));
        let text = shown.to_string();
        assert!(
            !text.contains('/') && !text.contains("picked") && !text.contains(".mc"),
            "a path or a file name reached the UI: {text}"
        );
    }
}

/// App state after `files` were dropped on the main window at `at`.
fn dropped(files: &[PathBuf], at: Instant) -> Dropped {
    let dropped = Dropped::default();
    let event = WindowEvent::DragDrop(DragDropEvent::Drop {
        paths: files.to_vec(),
        position: PhysicalPosition::new(1.0, 2.0),
    });
    dropped.record(MAIN_WINDOW, &event, at);
    dropped
}

fn import_dropped(data: &Path, profile: &str, dropped: &Dropped, now: Instant) -> Value {
    value(run(content_import_dropped_from(
        data.to_owned(),
        id(profile),
        dropped,
        now,
    )))
}

#[test]
fn a_drop_is_imported_once() {
    let test = "dropped-once";
    let data = data_with_profiles(test);
    let now = Instant::now();
    let last = dropped(
        &[
            picked(test, "hill.mcworld", &world_zip("", "Hill")),
            picked(
                test,
                "stone.mcpack",
                &pack_zip("", "Stone", STONE, "resources"),
            ),
        ],
        now,
    );
    let shown = import_dropped(&data, "p2", &last, now);
    assert_eq!(shown["added"][0]["name"], "Hill", "{shown}");
    assert_eq!(shown["added"][0]["kind"], "world");
    assert_eq!(shown["added"][1]["name"], "Stone");
    assert_eq!(shown["added"].as_array().map(Vec::len), Some(2));
    assert_eq!(shown["failures"], json!([]));

    assert_eq!(import_dropped(&data, "p2", &last, now), Value::Null);
    let worlds = value(run(content_worlds_from(data.clone(), id("p2"))));
    assert_eq!(worlds.as_array().map(Vec::len), Some(1), "{worlds}");
}

#[test]
fn no_drop_or_one_more_than_thirty_seconds_old_is_null_and_imports_nothing() {
    let test = "dropped-late";
    let data = data_with_profiles(test);
    let at = Instant::now();
    assert_eq!(
        import_dropped(&data, "p2", &Dropped::default(), at),
        Value::Null
    );
    let file = picked(test, "hill.mcworld", &world_zip("", "Hill"));
    let last = dropped(&[file], at);
    let late = at + Duration::from_millis(30_001);
    assert_eq!(import_dropped(&data, "p2", &last, late), Value::Null);
    assert_eq!(import_dropped(&data, "p2", &last, at), Value::Null);
    assert!(!worlds_dir(&data, "p2").exists());
}

#[test]
fn a_dropped_file_or_folder_that_is_not_a_world_pack_or_add_on_is_not_content() {
    let test = "dropped-other";
    let data = data_with_profiles(test);
    let world = world_zip("", "Hill");
    let folder = picked(test, "inside.txt", b"text").with_file_name("a-folder");
    let named_folder = folder.with_file_name("folder.mcworld");
    for folder in [&folder, &named_folder] {
        fs::create_dir_all(folder).unwrap();
    }
    let files = [
        picked(test, "hill.zip", &world),
        picked(test, "hill", &world),
        folder,
        named_folder,
        picked(test, "good.MCWORLD", &world),
    ];
    let now = Instant::now();
    let shown = import_dropped(&data, "p2", &dropped(&files, now), now);
    assert_eq!(
        shown["failures"],
        json!(["not_content", "not_content", "not_content", "not_content"])
    );
    assert_eq!(shown["added"].as_array().map(Vec::len), Some(1), "{shown}");
}

#[test]
fn no_dropped_import_output_holds_a_path_or_a_dropped_files_name() {
    let test = "dropped-no-path";
    let data = data_with_profiles(test);
    let files = [
        picked(test, "dropped-one.mcworld", &world_zip("", "Hill")),
        picked(test, "dropped-two.mcworld", b"not a zip"),
        picked(test, "dropped-three.txt", b"text"),
        picked(test, "dropped-four.mcworld", b"").with_file_name("dropped-none.mcworld"),
        // The names inside are empty, so the item is named after its new folder and not after the file.
        picked(test, "dropped-five.mcworld", &world_zip("", "")),
    ];
    let now = Instant::now();
    for (profile, added, failed) in [("p2", 2, 3), ("p9", 0, 5)] {
        let shown = import_dropped(&data, profile, &dropped(&files, now), now);
        assert_eq!(shown["added"].as_array().map(Vec::len), Some(added));
        assert_eq!(shown["failures"].as_array().map(Vec::len), Some(failed));
        let text = shown.to_string();
        assert!(
            !text.contains('/') && !text.contains("dropped") && !text.contains(".mc"),
            "a path or a file name reached the UI: {text}"
        );
    }
}

/// The kinds as the page names them, each with its folder under `games/com.mojang`.
const KINDS: [(&str, &str); 3] = [
    ("world", "minecraftWorlds"),
    ("resource_pack", "resource_packs"),
    ("behavior_pack", "behavior_packs"),
];

/// A data folder where `p1` and `p2` each hold a world, a resource pack and a behavior pack, all with the id `same`.
fn data_with_items(test: &str) -> PathBuf {
    let data = data_with_profiles(test);
    for profile in ["p1", "p2"] {
        for (_, folder) in KINDS {
            fill(&item(&data, profile, folder, "same"));
        }
    }
    data
}

fn item(data: &Path, profile: &str, folder: &str, id: &str) -> PathBuf {
    paths::profile_data_dir(data, profile)
        .join("games/com.mojang")
        .join(folder)
        .join(id)
}

fn fill(folder: &Path) {
    fs::create_dir_all(folder.join("db")).unwrap();
    fs::write(folder.join("level.dat"), folder.to_string_lossy().as_ref()).unwrap();
    fs::write(folder.join("db/CURRENT"), b"MANIFEST-000001\n").unwrap();
}

/// Everything under `folder`: a file with its bytes, a link with where it leads, a folder with nothing.
fn contents(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let kind = fs::symlink_metadata(&path).unwrap().file_type();
        let holds = if kind.is_dir() {
            found.extend(contents(&path));
            Vec::new()
        } else if kind.is_symlink() {
            fs::read_link(&path).unwrap().into_os_string().into_vec()
        } else {
            fs::read(&path).unwrap()
        };
        found.insert(path, holds);
    }
    found
}

fn delete(data: &Path, profile: &str, kind: &str, item: &str) -> Value {
    value(run(content_delete_from(
        data.to_owned(),
        id(profile),
        id(kind),
        id(item),
    )))
}

#[test]
fn a_delete_takes_the_one_item_and_leaves_the_same_id_in_other_kinds_and_profiles() {
    for (kind, folder) in KINDS {
        let data = data_with_items(&format!("delete-{kind}"));
        let gone = item(&data, "p2", folder, "same");
        let mut left = contents(&data);
        left.retain(|path, _| !path.starts_with(&gone));
        assert_eq!(delete(&data, "p2", kind, "same"), json!(null), "{kind}");
        assert!(!gone.exists(), "{kind}");
        assert_eq!(contents(&data), left, "{kind}");

        assert_eq!(
            delete(&data, "p2", kind, "same"),
            json!({"error": "unknown_item"}),
            "{kind}"
        );
        assert_eq!(contents(&data), left, "{kind}");
    }
}

#[test]
fn a_delete_takes_each_name_exactly_as_given() {
    let data = data_with_items("delete-exact");
    fill(&item(&data, "p2", "minecraftWorlds", "caf\u{e9}"));
    let before = contents(&data);
    for (profile, kind, item, error) in [
        ("P2", "world", "same", "unknown_profile"),
        (" p2", "world", "same", "unknown_profile"),
        ("p2 ", "world", "same", "unknown_profile"),
        ("p9", "world", "same", "unknown_profile"),
        ("", "world", "same", "unknown_profile"),
        ("p2", "World", "same", "unknown_item"),
        ("p2", " world", "same", "unknown_item"),
        ("p2", "world\n", "same", "unknown_item"),
        ("p2", "worlds", "same", "unknown_item"),
        ("p2", "minecraftWorlds", "same", "unknown_item"),
        ("p2", "resource-pack", "same", "unknown_item"),
        ("p2", "skin_pack", "same", "unknown_item"),
        ("p2", "", "same", "unknown_item"),
        ("p2", "world", "Same", "unknown_item"),
        ("p2", "world", " same", "unknown_item"),
        ("p2", "world", "same ", "unknown_item"),
        ("p2", "world", "same/", "unknown_item"),
        ("p2", "world", "cafe\u{301}", "unknown_item"),
        ("p2", "world", "../resource_packs/same", "unknown_item"),
        ("p2", "world", ".", "unknown_item"),
        ("p2", "world", "", "unknown_item"),
    ] {
        assert_eq!(
            delete(&data, profile, kind, item),
            json!({ "error": error }),
            "{profile:?} {kind:?} {item:?}"
        );
        assert_eq!(contents(&data), before, "{profile:?} {kind:?} {item:?}");
    }
}

#[test]
fn an_id_with_spaces_around_it_deletes_that_folder_and_not_the_one_without() {
    let data = data_with_items("delete-spaces");
    let left = contents(&data);
    let spaced = item(&data, "p2", "minecraftWorlds", " same ");
    fill(&spaced);
    assert_eq!(delete(&data, "p2", "world", " same "), json!(null));
    assert!(!spaced.exists());
    assert_eq!(contents(&data), left);
}

#[test]
fn a_delete_while_the_profiles_game_runs_is_playing_and_removes_nothing() {
    let data = data_with_items("delete-playing");
    let game = FakeGame::start(&data, "p2");
    let before = contents(&data);
    for (kind, _) in KINDS {
        assert_eq!(
            delete(&data, "p2", kind, "same"),
            json!({"error": "playing"}),
            "{kind}"
        );
        assert_eq!(contents(&data), before, "{kind}");
    }
    drop(game);
    assert_eq!(delete(&data, "p2", "world", "same"), json!(null));
}

#[test]
fn a_delete_that_fails_removes_nothing_and_gives_a_kind_without_a_path() {
    let unreadable = data_with_items("delete-unreadable");
    let worlds = worlds_dir(&unreadable, "p2");
    let before = contents(&unreadable);
    fs::set_permissions(&worlds, fs::Permissions::from_mode(0o000)).unwrap();
    let shown = delete(&unreadable, "p2", "world", "same");
    fs::set_permissions(&worlds, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(shown, json!({"error": "disk"}));
    assert_eq!(contents(&unreadable), before);

    let locked = data_with_items("delete-locked");
    let worlds = worlds_dir(&locked, "p2");
    let before = contents(&locked);
    fs::set_permissions(&worlds, fs::Permissions::from_mode(0o555)).unwrap();
    let shown = delete(&locked, "p2", "world", "same");
    fs::set_permissions(&worlds, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(shown, json!({"error": "folder_unwritable"}));
    assert_eq!(contents(&locked), before);

    let unsure = data_with_items("delete-bad-record");
    fs::write(unsure.join(launch::RUNNING_FILE), b"not a record").unwrap();
    let before = contents(&unsure);
    assert_eq!(
        delete(&unsure, "p2", "world", "same"),
        json!({"error": "disk"})
    );
    assert_eq!(contents(&unsure), before);
}

#[test]
fn a_delete_through_a_linked_folder_is_disk_and_leaves_what_the_link_leads_to() {
    let data = data_with_items("delete-linked");
    let linked = data_with_profiles("delete-linked-from");
    fs::create_dir_all(linked.join(paths::PROFILE_DATA_DIR)).unwrap();
    symlink(
        paths::profile_data_dir(&data, "p2"),
        paths::profile_data_dir(&linked, "p2"),
    )
    .unwrap();
    let before = (contents(&data), contents(&linked));
    for (kind, _) in KINDS {
        assert_eq!(
            delete(&linked, "p2", kind, "same"),
            json!({"error": "disk"}),
            "{kind}"
        );
        assert_eq!((contents(&data), contents(&linked)), before, "{kind}");
    }
}
