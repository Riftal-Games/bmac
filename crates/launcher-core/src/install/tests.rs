use std::os::unix::fs::{MetadataExt, symlink};

use super::leftovers::{TempFolder, process_alive};
use super::lock::DownloadLock;
use super::*;
use crate::apk::fixture::{self, Encoding, Manifest, VERSION_CODE, VERSION_NAME, Value};

/// A `cancel` that is never set.
static GO_ON: AtomicBool = AtomicBool::new(false);

/// Waits, as a child that another test is starting shares a lock until its exec.
fn wait_for_lock(versions: &Path) -> VersionsLock<'_> {
    VersionsLock::take_until(versions, || false)
        .unwrap()
        .unwrap()
}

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
fn temp_folder_names_tell_an_extraction_from_a_folder_moved_aside() {
    for (name, pid) in [
        (".extract-1.21.72.01-4321-0", 4321),
        (".extract-a-b-12-3", 12),
    ] {
        let extraction = Some(TempFolder::Extraction { pid });
        assert_eq!(TempFolder::parse(name), extraction, "{name}");
        let aside = format!("{name}-aside");
        assert_eq!(TempFolder::parse(&aside), Some(TempFolder::Aside));
    }
    for name in [
        ".extract-1.0-12",
        ".extract--12-0",
        ".extract-1.0-x-0",
        ".extract-1.0-12-",
        ".extract-1.0-99999999999-0",
        ".extract-1.0-12-0-asides",
        ".extract-1.0-12-aside",
        ".extract-aside",
        "extract-1.0-12-0",
        "1.0-12-0-aside",
        "1.0",
    ] {
        assert_eq!(TempFolder::parse(name), None, "{name}");
    }
}

#[test]
fn leftovers_go_and_nothing_else_does() {
    let root = scratch("leftovers");
    let versions = root.join("versions");
    let outside = root.join("outside");
    fs::create_dir_all(outside.join("keep")).unwrap();
    fs::create_dir_all(&versions).unwrap();
    let own = std::process::id();
    let gone = [
        ".extract-1.0-7-0".to_owned(),
        ".extract-1.0-7-0-aside".to_owned(),
        ".extract-1.0-8-1-aside".to_owned(),
        format!(".extract-1.0-{own}-0-aside"),
    ];
    let kept = [
        ".extract-1.0-8-0".to_owned(),
        format!(".extract-1.0-{own}-0"),
        ".extract-1.0".to_owned(),
        "1.0".to_owned(),
        "1.0-7-0-aside".to_owned(),
    ];
    for name in gone.iter().chain(&kept) {
        fs::create_dir_all(versions.join(name).join("lib")).unwrap();
    }
    symlink(&outside, versions.join(&gone[1]).join("linked")).unwrap();
    for name in [".extract-1.0-7-1", ".extract-1.0-7-1-aside"] {
        fs::write(versions.join(name), "a file").unwrap();
    }
    for name in [".extract-1.0-7-2", ".extract-1.0-7-2-aside"] {
        symlink(&outside, versions.join(name)).unwrap();
    }

    let lock = wait_for_lock(&versions);
    // This process counts as dead here: its extractions stay whatever `alive` says.
    let removed = lock.remove_leftovers_unless(&|pid| pid == 8);

    assert_eq!(removed, gone.len());
    let mut left: Vec<String> = kept.to_vec();
    left.extend([1, 2].map(|n| format!(".extract-1.0-7-{n}")));
    left.extend([1, 2].map(|n| format!(".extract-1.0-7-{n}-aside")));
    left.sort();
    assert_eq!(names_in(&versions), left);
    for name in &kept {
        assert!(versions.join(name).join("lib").is_dir(), "{name}");
    }
    assert!(outside.join("keep").is_dir());
}

#[test]
fn a_missing_or_linked_versions_folder_cannot_be_locked() {
    let root = scratch("unlockable");
    assert!(VersionsLock::take_until(&root.join("missing"), || true).is_err());
    fs::create_dir(root.join("real")).unwrap();
    symlink(root.join("real"), root.join("linked")).unwrap();
    assert!(VersionsLock::take_until(&root.join("linked"), || true).is_err());
}

#[test]
fn a_version_folder_is_moved_aside_only_under_the_lock() {
    let versions = scratch("locked_move").join("versions");
    let folder = complete_folder(&versions, "1.0");
    fs::remove_file(folder.join(apk::MANIFEST_ENTRY)).unwrap();
    let held = std::cell::Cell::new(false);

    make_room_with(&versions, "1.0", &mut || false, &|_| {
        let other = fs::File::open(&versions).unwrap();
        held.set(other.try_lock().is_err());
    })
    .unwrap();

    assert!(held.get());
    wait_for_lock(&versions);
}

#[test]
fn a_cancel_ends_the_wait_for_the_lock_and_leaves_the_folder() {
    let versions = scratch("cancelled_wait").join("versions");
    let folder = complete_folder(&versions, "1.0");
    fs::remove_file(folder.join(apk::MANIFEST_ENTRY)).unwrap();
    let _held = wait_for_lock(&versions);

    let set = make_room(&versions, "1.0", &AtomicBool::new(true));
    let mut polls = 0;
    let mut set_later = || {
        polls += 1;
        polls == 3
    };
    let later = make_room_with(&versions, "1.0", &mut set_later, &|_| {});

    for result in [set, later] {
        let Err(InstallError::Download { file, error }) = result else {
            panic!("{result:?}");
        };
        assert_eq!((&*file, error), ("1.0", DownloadError::Cancelled));
    }
    assert_eq!(names_in(&versions), ["1.0"]);
    assert_eq!(fs::read(folder.join("kept.txt")).unwrap(), b"kept");
}

#[test]
fn a_version_completed_during_the_wait_for_the_lock_is_never_moved() {
    let versions = scratch("completed_in_wait").join("versions");
    let folder = complete_folder(&versions, "1.0");
    fs::remove_file(folder.join(apk::MANIFEST_ENTRY)).unwrap();
    let inode = fs::metadata(&folder).unwrap().ino();
    let mut held = Some(wait_for_lock(&versions));
    let mut complete_and_release = || {
        fs::write(folder.join(apk::MANIFEST_ENTRY), b"").unwrap();
        held = None;
        false
    };

    let result = make_room_with(&versions, "1.0", &mut complete_and_release, &|_| {
        panic!("the complete version is about to be moved")
    });

    assert!(
        matches!(&result, Err(InstallError::AlreadyInstalled { version }) if version == "1.0"),
        "{result:?}"
    );
    assert_eq!(names_in(&versions), ["1.0"]);
    assert_eq!(fs::metadata(&folder).unwrap().ino(), inode);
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

    let result = make_room(&versions, "1.0", &GO_ON);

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
        make_room(&versions, name, &GO_ON).unwrap();
    }
    make_room(&versions, "5.0", &GO_ON).unwrap();

    assert_eq!(names_in(&versions), ["4.0"]);
}

#[test]
fn a_moved_aside_folder_that_cannot_be_deleted_goes_with_the_next_leftovers() {
    use std::os::unix::fs::PermissionsExt;
    let versions = scratch("undeletable").join("versions");
    let folder = complete_folder(&versions, "1.0");
    fs::remove_file(folder.join(apk::MANIFEST_ENTRY)).unwrap();
    let locked = folder.join("lib");
    // A read-only folder lets no file in it be deleted.
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();

    let result = make_room(&versions, "1.0", &GO_ON);

    let left = names_in(&versions);
    for name in &left {
        let path = versions.join(name).join("lib");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    result.unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].starts_with(".extract-1.0-"), "{left:?}");
    wait_for_lock(&versions).remove_leftovers();
    assert!(names_in(&versions).is_empty());
}

#[test]
fn a_version_folder_that_cannot_be_moved_aside_is_a_write_error() {
    use std::os::unix::fs::PermissionsExt;
    let versions = scratch("unmovable").join("versions");
    fs::create_dir_all(versions.join("1.0")).unwrap();
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o555)).unwrap();

    let result = make_room(&versions, "1.0", &GO_ON);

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

    let result = make_room(&versions, "1.0", &GO_ON);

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

    let result = make_room_with(&versions, "1.0", &mut || false, &|target| {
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

/// Runs [`extract`] on a made-up APK in `data`, beside what a delete of this process could not remove, and returns the
/// path of that.
fn extract_beside_a_leftover(data: &Path, before: impl FnOnce(&Path)) -> PathBuf {
    let versions = data.join("versions");
    let left = versions.join(format!(".extract-1.0-{}-0-aside", std::process::id()));
    fs::create_dir_all(left.join("lib")).unwrap();
    let game = Value::Str("com.mojang.minecraftpe".to_owned());
    let manifest = Manifest::base(Encoding::Utf8).with("package", false, game);
    let entries = [
        (apk::MANIFEST_ENTRY, &*manifest.to_axml()),
        (apk::extract::GAME_LIBRARY, b"so".as_slice()),
    ];
    let apks = [data.join("base.apk")];
    fs::write(&apks[0], fixture::zip(&entries)).unwrap();
    before(&versions);
    let code = u64::from(VERSION_CODE);
    let extracted = extract(code, VERSION_NAME, &apks, data, &mut |_| {}, &free_space);
    assert!(installed::is_complete(&extracted.unwrap()));
    left
}

#[test]
fn a_download_removes_what_a_delete_left() {
    let left = extract_beside_a_leftover(&scratch("sweeps"), |_| {});
    assert!(!left.exists());
}

#[test]
fn a_download_does_not_wait_to_remove_what_a_delete_left() {
    let (done, is_done) = std::sync::mpsc::channel::<()>();
    let left = extract_beside_a_leftover(&scratch("sweeps_later"), |versions| {
        let held = fs::File::open(versions).unwrap();
        held.lock().unwrap();
        // A download that waits gets the lock in the end, and then removes the folder.
        std::thread::spawn(move || {
            let _ = is_done.recv_timeout(Duration::from_secs(10));
            drop(held);
        });
    });
    assert!(left.exists());
    drop(done);
}

fn is_in_use(result: Result<DownloadLock, InstallError>) -> bool {
    matches!(
        result,
        Err(InstallError::Download {
            error: DownloadError::InUse,
            ..
        })
    )
}

#[test]
fn one_download_of_a_version_holds_its_lock_at_a_time() {
    let data = scratch("lock");
    let first = DownloadLock::take(&data, "1.0").unwrap();
    assert!(is_in_use(DownloadLock::take(&data, "1.0")));
    let other = DownloadLock::take(&data, "2.0").unwrap();
    let file = first.path().join("base.apk.part");
    fs::write(&file, "kept").unwrap();

    drop(first);

    let next = DownloadLock::take(&data, "1.0").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "kept");
    fs::remove_file(&file).unwrap();
    drop(next);
    assert!(!file.parent().unwrap().exists());
    drop(other);
    assert!(!data.join(DOWNLOADS_DIR).exists());
}

#[test]
fn a_lock_on_a_folder_that_its_last_holder_removed_does_not_count() {
    let data = scratch("lock_removed");
    let held = AtomicBool::new(false);
    let taken = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..500 {
                    if let Ok(lock) = DownloadLock::take(&data, "1.0") {
                        assert!(!held.swap(true, Ordering::SeqCst), "two holders");
                        assert!(lock.path().is_dir());
                        taken.fetch_add(1, Ordering::SeqCst);
                        held.store(false, Ordering::SeqCst);
                    }
                }
            });
        }
    });
    assert!(taken.into_inner() > 0);
}

#[test]
fn clearing_a_download_folder_follows_no_link_and_keeps_the_lock() {
    let data = scratch("lock_clear");
    let outside = data.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("kept.txt"), "kept").unwrap();
    let lock = DownloadLock::take(&data, "1.0").unwrap();
    fs::write(lock.path().join("base.apk"), "").unwrap();
    fs::create_dir(lock.path().join("folder")).unwrap();
    fs::write(lock.path().join("folder/file"), "").unwrap();
    symlink(&outside, lock.path().join("link")).unwrap();

    lock.clear();

    assert_eq!(fs::read_dir(lock.path()).unwrap().count(), 0);
    assert!(outside.join("kept.txt").is_file());
    assert!(is_in_use(DownloadLock::take(&data, "1.0")));
}

#[test]
fn a_download_folder_that_is_a_link_or_a_file_cannot_be_locked() {
    let data = scratch("lock_link");
    let outside = data.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::create_dir(data.join(DOWNLOADS_DIR)).unwrap();
    symlink(&outside, data.join(DOWNLOADS_DIR).join("1.0")).unwrap();
    fs::write(data.join(DOWNLOADS_DIR).join("2.0"), "").unwrap();
    for name in ["1.0", "2.0"] {
        let result = DownloadLock::take(&data, name).map(|_| ());
        assert!(
            matches!(
                result,
                Err(InstallError::Download {
                    error: DownloadError::Disk(_),
                    ..
                })
            ),
            "{name}: {result:?}"
        );
    }
}
