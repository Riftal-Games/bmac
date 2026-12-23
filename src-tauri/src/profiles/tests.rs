use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::task::{Context, Waker};
use std::thread;
use std::time::{Duration, Instant};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::content;
use launcher_core::content::fixture::FakeGame;
use launcher_core::launch::{self, RUNNING_FILE};
use launcher_core::paths::{self, PROFILE_DATA_DIR};
use launcher_core::profiles::PROFILES_FILE;
use serde::Serialize;
use serde_json::{Value, json};

use super::{
    Sides, profiles_create_from, profiles_delete_from, profiles_duplicate_from, profiles_list_from,
    profiles_rename_from, profiles_set_version_from, profiles_set_window_from,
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
        value(run(profiles_delete_from(dir.clone(), name("p1"), None))),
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

fn worlds_dir(data: &Path, id: &str) -> PathBuf {
    paths::profile_data_dir(data, id).join("games/com.mojang/minecraftWorlds")
}

/// A data folder whose profile `p2`, "Survival", has the world `w1`.
fn data_with_world(test: &str) -> PathBuf {
    let data = scratch(test);
    run(profiles_create_from(
        data.clone(),
        name("Survival"),
        Some(name("1.26.71.1")),
    ))
    .unwrap();
    let world = worlds_dir(&data, "p2").join("w1");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("levelname.txt"), "World One").unwrap();
    fs::write(world.join("level.dat"), "level").unwrap();
    data
}

fn duplicate(data: &Path, id: &str) -> Value {
    value(run(profiles_duplicate_from(data.to_owned(), name(id))))
}

/// The profiles file's text, and the names in the folder of the profiles' game data.
fn saved(data: &Path) -> (String, Vec<String>) {
    let mut names: Vec<String> = fs::read_dir(data.join(PROFILE_DATA_DIR))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    (fs::read_to_string(data.join(PROFILES_FILE)).unwrap(), names)
}

/// Checks that a duplicate of `p2` fails with `kind` and adds no profile and no folder.
fn assert_refused(data: &Path, kind: &str) {
    let before = saved(data);
    assert_eq!(duplicate(data, "p2"), json!({"error": kind}));
    assert_eq!(saved(data), before);
}

#[test]
fn a_duplicate_is_a_new_profile_with_the_sources_settings_and_worlds() {
    let data = data_with_world("duplicate");
    run(profiles_set_window_from(
        data.clone(),
        name("p2"),
        window(json!({"width": 1600, "height": 900})),
    ))
    .unwrap();
    let copy = json!({
        "id": "p3",
        "name": "Survival copy",
        "version": "1.26.71.1",
        "window": {"width": 1600, "height": 900},
    });
    assert_eq!(duplicate(&data, "p2"), copy);
    assert_eq!(value(run(profiles_list_from(data.clone())))[2], copy);
    let worlds = content::worlds(&data, "p3").unwrap();
    assert_eq!(worlds.len(), 1);
    assert_eq!((worlds[0].id(), worlds[0].name()), ("w1", "World One"));
}

#[test]
fn a_duplicate_of_an_id_no_profile_has_is_unknown_profile() {
    let data = data_with_world("duplicate-unknown");
    let before = saved(&data);
    for id in ["p9", "", "../p2"] {
        assert_eq!(
            duplicate(&data, id),
            json!({"error": "unknown_profile"}),
            "{id:?}"
        );
    }
    assert_eq!(saved(&data), before);
}

#[test]
fn a_duplicate_while_any_profiles_game_runs_is_playing() {
    for player in ["p1", "p2"] {
        let data = data_with_world(&format!("duplicate-playing-{player}"));
        let game = FakeGame::start(&data, player);
        assert_refused(&data, "playing");
        drop(game);
        assert_eq!(duplicate(&data, "p2")["id"], "p3");
    }
}

#[test]
fn a_duplicate_that_cannot_read_a_file_or_the_running_games_record_is_disk() {
    let data = data_with_world("duplicate-disk");
    let level = worlds_dir(&data, "p2").join("w1/level.dat");
    fs::set_permissions(&level, fs::Permissions::from_mode(0o000)).unwrap();
    assert_refused(&data, "disk");
    fs::set_permissions(&level, fs::Permissions::from_mode(0o644)).unwrap();

    fs::write(data.join(RUNNING_FILE), "not json").unwrap();
    assert_refused(&data, "disk");
    fs::remove_file(data.join(RUNNING_FILE)).unwrap();
    assert_eq!(duplicate(&data, "p2")["id"], "p3");
}

#[test]
fn a_duplicate_into_a_read_only_folder_is_folder_unwritable() {
    let data = data_with_world("duplicate-read-only");
    let all = data.join(PROFILE_DATA_DIR);
    let before = saved(&data);
    fs::set_permissions(&all, fs::Permissions::from_mode(0o555)).unwrap();
    let shown = duplicate(&data, "p2");
    fs::set_permissions(&all, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(shown, json!({"error": "folder_unwritable"}));
    assert_eq!(saved(&data), before);
}

#[test]
fn a_duplicate_of_a_world_being_written_to_is_changed() {
    let data = data_with_world("duplicate-changed");
    let level = worlds_dir(&data, "p2").join("w1/level.dat");
    let copied = AtomicBool::new(false);
    let (wrote, written) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| {
            while !copied.load(Ordering::SeqCst) {
                fs::write(&level, "level").unwrap();
                let _ = wrote.send(());
            }
        });
        written.recv().unwrap();
        // On a busy Mac the writer can rest for all of one copy, which then succeeds.
        let deadline = Instant::now() + Duration::from_secs(30);
        let (shown, before) = loop {
            let before = saved(&data);
            let shown = duplicate(&data, "p2");
            if shown.get("error").is_some() || Instant::now() >= deadline {
                break (shown, before);
            }
        };
        copied.store(true, Ordering::SeqCst);
        assert_eq!(shown, json!({"error": "changed"}));
        assert_eq!(saved(&data), before);
    });
}

#[test]
fn a_duplicate_of_a_profile_with_a_link_is_uncopyable() {
    let outside = scratch("duplicate-outside");
    let data = data_with_world("duplicate-link");
    let link = worlds_dir(&data, "p2").join("w1/linked");
    symlink(&outside, &link).unwrap();
    assert_refused(&data, "uncopyable");
    fs::remove_file(&link).unwrap();

    let worlds = worlds_dir(&data, "p2");
    let moved = outside.join("minecraftWorlds");
    fs::rename(&worlds, &moved).unwrap();
    symlink(&moved, &worlds).unwrap();
    assert_refused(&data, "uncopyable");
}

#[test]
fn a_duplicate_that_waits_does_not_block_the_thread_that_asked() {
    let data = data_with_world("duplicate-waits");
    let claim = launch::claim(&data).unwrap();
    let (polled, first) = mpsc::channel();
    thread::scope(|scope| {
        let asking = scope.spawn(|| {
            let mut copying = Box::pin(profiles_duplicate_from(data.clone(), name("p2")));
            let answer = copying
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()));
            polled.send(answer.is_pending()).unwrap();
            run(copying)
        });
        let pending = first.recv_timeout(Duration::from_secs(10));
        drop(claim);
        assert_eq!(pending, Ok(true));
        assert_eq!(asking.join().unwrap().unwrap().id(), "p3");
    });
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
        run(profiles_delete_from(dir.clone(), name("p9"), None)).unwrap_err(),
        ErrorKind::UnknownProfile
    );
}

#[test]
fn the_last_profile_is_last_profile_and_stays() {
    let dir = scratch("last");
    assert_eq!(
        run(profiles_delete_from(dir.clone(), name("p1"), None)).unwrap_err(),
        ErrorKind::LastProfile
    );
    assert_eq!(
        value(run(profiles_list_from(dir.clone()))),
        json!([{"id": "p1", "name": "Default", "version": null, "window": null}])
    );
}

fn delete(data: &Path, id: &str, with_data: Option<bool>) -> Value {
    value(run(profiles_delete_from(
        data.to_owned(),
        name(id),
        with_data,
    )))
}

#[test]
fn a_delete_keeps_the_worlds_unless_it_is_asked_for_them_with_true() {
    // `None` is what Tauri gives for a call without the argument, or with null.
    for (n, with_data) in [None, Some(false)].into_iter().enumerate() {
        let data = data_with_world(&format!("delete-keeps-{n}"));
        assert_eq!(delete(&data, "p2", with_data), Value::Null);
        assert_eq!(run(profiles_list_from(data.clone())).unwrap().len(), 1);
        let level = worlds_dir(&data, "p2").join("w1/level.dat");
        assert_eq!(fs::read(level).unwrap(), b"level", "{with_data:?}");
    }

    let data = data_with_world("delete-with-data");
    fs::create_dir_all(worlds_dir(&data, "p1").join("w1")).unwrap();
    assert_eq!(delete(&data, "p2", Some(true)), Value::Null);
    let (profiles, folders) = saved(&data);
    assert!(!profiles.contains("p2"), "{profiles}");
    assert_eq!(folders, ["p1"]);
}

#[test]
fn a_refused_delete_with_data_says_why_and_keeps_the_worlds() {
    let data = data_with_world("delete-refused");
    let before = saved(&data);
    let refused = |id: &str, kind: &str| {
        assert_eq!(delete(&data, id, Some(true)), json!({"error": kind}));
        assert_eq!(saved(&data), before);
        assert!(worlds_dir(&data, "p2").join("w1/level.dat").is_file());
    };
    refused("p9", "unknown_profile");
    let game = FakeGame::start(&data, "p2");
    refused("p2", "playing");
    drop(game);

    let all = data.join(PROFILE_DATA_DIR);
    fs::set_permissions(&all, fs::Permissions::from_mode(0o555)).unwrap();
    refused("p2", "folder_unwritable");
    fs::set_permissions(&all, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(delete(&data, "p1", Some(true)), Value::Null);
    assert_eq!(
        delete(&data, "p2", Some(true)),
        json!({"error": "last_profile"})
    );
    assert!(worlds_dir(&data, "p2").join("w1/level.dat").is_file());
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
        duplicate(&dir, "p2"),
        duplicate(&dir, "p9"),
        value(run(profiles_delete_from(dir.clone(), name("p2"), None))),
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
        value(run(profiles_delete_from(dir.clone(), name("p1"), None))),
    ];
    // launcher-core's own error names the linked item, and then the record's full path.
    let world = worlds_dir(&dir, "p1").join("w1");
    fs::create_dir_all(&world).unwrap();
    symlink(&dir, world.join("linked")).unwrap();
    seen.push(duplicate(&dir, "p1"));
    seen.push(delete(&dir, "p1", Some(true)));
    fs::write(dir.join(RUNNING_FILE), "not json").unwrap();
    seen.push(duplicate(&dir, "p1"));
    seen.push(delete(&dir, "p1", Some(true)));
    fs::write(dir.join(PROFILES_FILE), "not json").unwrap();
    seen.push(value(run(profiles_list_from(dir.clone()))));
    seen.push(duplicate(&dir, "p1"));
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
