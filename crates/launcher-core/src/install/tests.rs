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
