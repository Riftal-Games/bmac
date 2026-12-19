use std::os::unix::fs::symlink;

use super::*;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-install-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn progress_passes_once_per_interval_and_once_when_complete() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut throttle = Throttle::new(start);
    let passed: Vec<bool> = [(0, false), (499, false), (500, false), (900, false)]
        .into_iter()
        .chain([(999, false), (1000, false), (1001, true), (1002, true)])
        .map(|(ms, complete)| throttle.ready(at(ms), complete))
        .collect();
    assert_eq!(
        passed,
        [false, false, true, false, false, true, true, false]
    );
}

#[test]
fn only_plain_version_names_are_accepted() {
    for name in ["1.21.72.01", "1.0", "a-b_c"] {
        assert!(plain_name(name), "{name}");
    }
    for name in ["", ".", "..", ".hidden", "1/2", "1.0 ", &"1".repeat(65)] {
        assert!(!plain_name(name), "{name}");
    }
}

#[test]
fn extraction_folder_names_give_their_pid() {
    assert_eq!(extraction_pid(".extract-1.21.72.01-4321-0"), Some(4321));
    assert_eq!(extraction_pid(".extract-a-b-12-3"), Some(12));
    for name in [
        ".extract-1.0-12",
        ".extract--12-0",
        ".extract-1.0-x-0",
        ".extract-1.0-12-",
        ".extract-1.0-99999999999-0",
        "extract-1.0-12-0",
        "1.0",
    ] {
        assert_eq!(extraction_pid(name), None, "{name}");
    }
}

#[test]
fn stale_extractions_go_and_nothing_else_does() {
    let root = scratch("stale");
    let versions = root.join("versions");
    let outside = root.join("outside");
    fs::create_dir_all(outside.join("keep")).unwrap();
    fs::create_dir_all(&versions).unwrap();
    let dead = versions.join(".extract-1.0-7-0");
    let alive = versions.join(".extract-1.0-8-0");
    let other = versions.join(".extract-1.0");
    let version = versions.join("1.0");
    for folder in [&dead, &alive, &other, &version] {
        fs::create_dir_all(folder.join("lib")).unwrap();
    }
    let file = versions.join(".extract-1.0-7-1");
    fs::write(&file, "a file").unwrap();
    let link = versions.join(".extract-1.0-7-2");
    symlink(&outside, &link).unwrap();

    let removed = remove_stale_extractions(&versions, &|pid| pid == 8);

    assert_eq!(removed, 1);
    assert!(!dead.exists());
    for kept in [&alive, &other, &version, &file] {
        assert!(kept.exists(), "{kept:?}");
    }
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert!(outside.join("keep").is_dir());
    assert_eq!(
        remove_stale_extractions(&root.join("missing"), &|_| false),
        0
    );
}

#[test]
fn the_running_process_and_a_dead_one_are_told_apart() {
    assert!(process_alive(std::process::id()));
    // launchd: another user's process answers EPERM. 0 and pids past i32 are no process id.
    for unsure in [1, 0, u32::MAX] {
        assert!(process_alive(unsure), "{unsure}");
    }
    let mut child = std::process::Command::new("/usr/bin/true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    assert!(!process_alive(pid));
}

#[test]
fn free_space_caps_the_extraction_size() {
    let default = Limits::default();
    assert_eq!(limits_for(1_000).max_total_bytes, 1_000);
    assert_eq!(limits_for(1_000).max_entries, default.max_entries);
    assert_eq!(limits_for(u64::MAX), default);
    assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
}

#[test]
fn apks_that_cannot_be_deleted_are_counted() {
    use std::os::unix::fs::PermissionsExt;
    let folder = scratch("not_deleted");
    let apks: Vec<PathBuf> = ["base.apk", "split.apk", "missing.apk"]
        .iter()
        .map(|name| folder.join(name))
        .collect();
    fs::write(&apks[0], "base").unwrap();
    fs::write(&apks[1], "split").unwrap();
    // A read-only folder lets no file in it be deleted.
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    let not_deleted = remove_apks(&apks);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(not_deleted, 2);
    assert_eq!(remove_apks(&apks), 0);
    assert!(!apks[0].exists() && !apks[1].exists());
}

/// A version folder that passes `installed::is_complete`, with one more file of the player's.
fn complete_folder(versions: &Path, name: &str) -> PathBuf {
    let folder = versions.join(name);
    let library = folder.join(apk::extract::GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(folder.join(apk::MANIFEST_ENTRY), b"").unwrap();
    fs::write(folder.join("kept.txt"), b"kept").unwrap();
    folder
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_complete_version_folder_is_already_installed_and_left_alone() {
    let versions = scratch("complete").join("versions");
    let folder = complete_folder(&versions, "1.0");

    let result = make_room(&versions, "1.0");

    assert!(
        matches!(&result, Err(InstallError::AlreadyInstalled { version }) if version == "1.0"),
        "{result:?}"
    );
    assert_eq!(fs::read(folder.join("kept.txt")).unwrap(), b"kept");
    assert!(installed::is_complete(&folder));
}

#[test]
fn an_incomplete_version_folder_is_moved_aside_and_deleted() {
    let versions = scratch("incomplete").join("versions");
    let no_manifest = complete_folder(&versions, "1.0");
    fs::remove_file(no_manifest.join(apk::MANIFEST_ENTRY)).unwrap();
    let no_library = complete_folder(&versions, "2.0");
    fs::remove_file(no_library.join(apk::extract::GAME_LIBRARY)).unwrap();
    fs::write(versions.join("3.0"), b"a file").unwrap();
    complete_folder(&versions, "4.0");

    for name in ["1.0", "2.0", "3.0"] {
        make_room(&versions, name).unwrap();
    }
    make_room(&versions, "5.0").unwrap();

    assert_eq!(names_in(&versions), ["4.0"]);
}

#[test]
fn a_moved_aside_folder_that_cannot_be_deleted_is_left_for_a_later_run() {
    use std::os::unix::fs::PermissionsExt;
    let versions = scratch("undeletable").join("versions");
    let folder = complete_folder(&versions, "1.0");
    fs::remove_file(folder.join(apk::MANIFEST_ENTRY)).unwrap();
    let locked = folder.join("lib");
    // A read-only folder lets no file in it be deleted.
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();

    let result = make_room(&versions, "1.0");

    let left = names_in(&versions);
    for name in &left {
        let path = versions.join(name).join("lib");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    result.unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].starts_with(".extract-1.0-"), "{left:?}");
    assert_eq!(extraction_pid(&left[0]), Some(std::process::id()));
}

#[test]
fn a_version_folder_that_cannot_be_moved_aside_is_a_write_error() {
    use std::os::unix::fs::PermissionsExt;
    let versions = scratch("unmovable").join("versions");
    fs::create_dir_all(versions.join("1.0")).unwrap();
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o555)).unwrap();

    let result = make_room(&versions, "1.0");

    fs::set_permissions(&versions, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        matches!(result, Err(InstallError::Extract(ExtractError::Write(_)))),
        "{result:?}"
    );
    assert_eq!(names_in(&versions), ["1.0"]);
}

#[test]
fn a_linked_version_folder_is_refused_and_its_target_kept() {
    let root = scratch("linked");
    let versions = root.join("versions");
    let elsewhere = complete_folder(&root, "elsewhere");
    fs::create_dir_all(&versions).unwrap();
    symlink(&elsewhere, versions.join("1.0")).unwrap();

    let result = make_room(&versions, "1.0");

    assert!(
        matches!(
            result,
            Err(InstallError::LinkedFolder { folder: "version" })
        ),
        "{result:?}"
    );
    assert!(
        fs::symlink_metadata(versions.join("1.0"))
            .unwrap()
            .is_symlink()
    );
    assert!(installed::is_complete(&elsewhere));
}

#[test]
fn a_folder_completed_before_the_move_is_put_back_as_already_installed() {
    let versions = scratch("completed_in_gap").join("versions");
    let folder = complete_folder(&versions, "1.0");
    fs::remove_file(folder.join(apk::MANIFEST_ENTRY)).unwrap();

    let result = make_room_with(&versions, "1.0", &|target| {
        fs::write(target.join(apk::MANIFEST_ENTRY), b"").unwrap();
    });

    assert!(
        matches!(&result, Err(InstallError::AlreadyInstalled { version }) if version == "1.0"),
        "{result:?}"
    );
    assert_eq!(names_in(&versions), ["1.0"]);
    assert!(installed::is_complete(&folder));
    assert_eq!(fs::read(folder.join("kept.txt")).unwrap(), b"kept");
}
