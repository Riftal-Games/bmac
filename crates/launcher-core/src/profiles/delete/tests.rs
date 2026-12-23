use std::collections::BTreeMap;
use std::io::Write;
use std::os::macos::fs::MetadataExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Once, mpsc};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, test_kill_process};

use super::*;
use crate::content;
use crate::content::fixture::{FakeGame, world_zip};
use crate::paths::{LOGS_DIR, PROFILE_DATA_DIR, profile_data_dir};
use crate::profiles::{DuplicateError, PROFILES_FILE, create, delete, duplicate};

/// How the name of a test's folder starts. The process id, a dash and the test's own name follow.
const TEST_PREFIX: &str = "bmac-delete-data-";

const WORLD: &str = "games/com.mojang/minecraftWorlds/w1/level.dat";

/// Files [`setup`] writes that are no listed profile's, ids that `p2` is the start of among them.
const NOT_A_PROFILES: [&str; 9] = [
    "versions/1.26.71.1/lib/arm64-v8a/libminecraftpe.so",
    "launch-files/mods/libmcpelauncher-updates.so",
    "game-run/1.26.71.1/assets",
    "game-xdg/data/mcpelauncher/file",
    "profile-data/aside-p2-0123456789abcdef/games/com.mojang/minecraftWorlds/old/level.dat",
    "profile-data/p20/games/com.mojang/minecraftWorlds/w1/level.dat",
    "logs/p20/20261219T153012Z.log",
    "game-cache/p20/cache",
    "p2/level.dat",
];

/// A test's folder, removed when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = Command::new("/bin/chmod")
            .args(["-R", "u+rwX"])
            .arg(&self.0)
            .status();
        let _ = remove(&self.0);
    }
}

impl Scratch {
    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    fn outside(&self) -> PathBuf {
        self.0.join("outside")
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Gives the profile `id` a world, a sign-in, a log and a cache, each naming the profile.
fn fill(data: &Path, id: &str) {
    let profile = profile_data_dir(data, id);
    write(&profile.join(WORLD), &format!("world of {id}"));
    write(&profile.join("xal/token"), &format!("sign-in of {id}"));
    write(
        &data.join("logs").join(id).join("20261219T153012Z.log"),
        &format!("log of {id}"),
    );
    write(
        &data.join("game-cache").join(id).join("shaders/a"),
        &format!("cache of {id}"),
    );
}

/// A data folder with the filled profiles `p1`, `p2` and `p3` and all of [`NOT_A_PROFILES`], beside a folder that is
/// not bmac's.
fn setup(test: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("{TEST_PREFIX}{}-{test}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let s = Scratch(fs::canonicalize(dir).unwrap());
    write(&s.outside().join("w1/level.dat"), "not bmac's");
    let data = s.data();
    for name in ["Two", "Three"] {
        create(&data, name, Some("1.26.71.1")).unwrap();
    }
    for id in ["p1", "p2", "p3"] {
        fill(&data, id);
    }
    for file in NOT_A_PROFILES {
        write(&data.join(file), file);
    }
    // The claim makes its lock file, which is not what the tests compare.
    drop(launch::claim(&data).unwrap());
    s
}

/// Every entry under `folder` by its path from there: a file's bytes, a link's target, a folder as `None`.
fn tree(folder: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            let holds = if kind.is_dir() {
                waiting.push(path.clone());
                None
            } else if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap();
                Some(target.into_os_string().into_encoded_bytes())
            } else {
                Some(fs::read(&path).unwrap())
            };
            let name = path.strip_prefix(folder).unwrap().to_str().unwrap();
            found.insert(name.to_owned(), holds);
        }
    }
    found
}

/// Whether `path` is in one of the folders of the profile `id`, or is one.
fn is_of(path: &str, id: &str) -> bool {
    PROFILE_FOLDERS.iter().any(|folder| {
        path.strip_prefix(&format!("{folder}/{id}"))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// [`tree`] without the folders of the profile `id` and without the profiles file.
fn tree_without(data: &Path, id: &str) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut tree = tree(data);
    tree.retain(|path, _| path != PROFILES_FILE && !is_of(path, id));
    tree
}

fn listed(data: &Path) -> Vec<String> {
    let profiles = list(data).unwrap();
    profiles
        .iter()
        .map(|profile| profile.id().to_owned())
        .collect()
}

/// Whether the profile `id` has all that [`fill`] gave it.
fn is_whole(data: &Path, id: &str) -> bool {
    let holds = |file: PathBuf, text: String| fs::read(file).is_ok_and(|b| b == text.as_bytes());
    let profile = profile_data_dir(data, id);
    holds(profile.join(WORLD), format!("world of {id}"))
        && holds(profile.join("xal/token"), format!("sign-in of {id}"))
        && holds(
            data.join("logs").join(id).join("20261219T153012Z.log"),
            format!("log of {id}"),
        )
        && holds(
            data.join("game-cache").join(id).join("shaders/a"),
            format!("cache of {id}"),
        )
}

/// Deletes the profile `id`, checks that it fails and changes nothing at all, and returns why.
fn refused(data: &Path, id: &str) -> DeleteDataError {
    let before = tree(data);
    let error = delete_with_data(data, id).unwrap_err();
    assert_eq!(tree(data), before, "{error}");
    error
}

fn chflags(flag: &str, path: &Path) {
    let changed = Command::new("/usr/bin/chflags")
        .args(["-h", flag])
        .arg(path)
        .status()
        .unwrap();
    assert!(changed.success());
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn the_profile_and_its_folders_go_and_every_other_byte_stays() {
    let s = setup("all");
    let data = s.data();
    let others = tree_without(&data, "p2");
    assert!(is_whole(&data, "p2"));

    delete_with_data(&data, "p2").unwrap();
    assert_eq!(listed(&data), ["p1", "p3"]);
    let left = tree(&data);
    assert!(!left.keys().any(|path| is_of(path, "p2")), "{left:?}");
    assert_eq!(tree_without(&data, "p2"), others);
    assert_eq!(create(&data, "New", None).unwrap().id(), "p4");
}

#[test]
fn a_plain_delete_leaves_every_file_of_the_profile() {
    let s = setup("plain");
    let data = s.data();
    let mut before = tree(&data);
    delete(&data, "p2").unwrap();
    assert_eq!(listed(&data), ["p1", "p3"]);
    let mut after = tree(&data);
    assert_ne!(before.remove(PROFILES_FILE), after.remove(PROFILES_FILE));
    assert_eq!(after, before);

    // Its data is no longer a profile's, so a delete with data does not reach it.
    let error = refused(&data, "p2");
    assert!(
        matches!(&error, DeleteDataError::Profiles(ProfileError::UnknownId { id }) if id == "p2"),
        "{error:?}"
    );
}

#[test]
fn an_id_no_profile_has_and_the_last_profile_are_refused() {
    let s = setup("refused");
    let data = s.data();
    for id in ["p9", "p20", "", ".", "..", "../data", "P2", "p2/", "p02"] {
        let error = refused(&data, id);
        assert!(
            matches!(&error, DeleteDataError::Profiles(ProfileError::UnknownId { id: named }) if named == id),
            "{id:?}: {error:?}"
        );
    }
    delete_with_data(&data, "p1").unwrap();
    delete_with_data(&data, "p2").unwrap();
    let error = refused(&data, "p3");
    assert!(
        matches!(error, DeleteDataError::Profiles(ProfileError::LastProfile)),
        "{error:?}"
    );
    assert!(is_whole(&data, "p3"));
}

#[test]
fn a_profiles_file_that_cannot_be_used_is_refused() {
    let s = setup("bad-file");
    let data = s.data();
    for text in ["not json", r#"{"schema":3}"#] {
        fs::write(data.join(PROFILES_FILE), text).unwrap();
        let error = refused(&data, "p2");
        assert!(matches!(error, DeleteDataError::Profiles(_)), "{error:?}");
    }
}

#[test]
fn a_profile_that_never_ran_or_has_only_a_log_is_deleted() {
    let s = setup("never-ran");
    let data = s.data();
    assert_eq!(create(&data, "New", None).unwrap().id(), "p4");
    delete_with_data(&data, "p4").unwrap();
    assert_eq!(listed(&data), ["p1", "p2", "p3"]);

    assert_eq!(create(&data, "Tried", None).unwrap().id(), "p5");
    let logs = data.join(LOGS_DIR).join("p5");
    write(&logs.join("a.log"), "log");
    delete_with_data(&data, "p5").unwrap();
    assert_eq!(listed(&data), ["p1", "p2", "p3"]);
    assert!(!logs.exists());

    let empty = s.0.join("empty");
    create(&empty, "Two", None).unwrap();
    delete_with_data(&empty, "p1").unwrap();
    assert_eq!(listed(&empty), ["p2"]);
    for data in [&data, &empty] {
        assert!(
            !tree(data)
                .keys()
                .any(|path| path.starts_with(DELETED_PREFIX))
        );
    }
}

#[test]
fn it_is_refused_while_a_game_runs() {
    for player in ["p2", "p1"] {
        let s = setup(&format!("playing-{player}"));
        let data = s.data();
        let game = FakeGame::start(&data, player);
        let before = (
            fs::read(data.join(PROFILES_FILE)).unwrap(),
            is_whole(&data, "p2"),
        );
        let error = delete_with_data(&data, "p2").unwrap_err();
        assert!(
            matches!(&error, DeleteDataError::Claim(LaunchError::Playing { profile }) if profile == player),
            "{error:?}"
        );
        let after = (
            fs::read(data.join(PROFILES_FILE)).unwrap(),
            is_whole(&data, "p2"),
        );
        assert_eq!(after, before);
        assert!(after.1);
        drop(game);
        delete_with_data(&data, "p2").unwrap();
    }
}

#[test]
fn no_game_can_start_until_every_file_is_removed() {
    let s = setup("claimed");
    let data = s.data();
    let (sender, claimed) = mpsc::channel();
    let mut steps = Vec::new();
    delete_with(&data, "p2", &mut |step| {
        if steps.is_empty() {
            let (data, sender) = (data.clone(), sender.clone());
            thread::spawn(move || {
                let claim = launch::claim(&data);
                let left = tree(&data)
                    .keys()
                    .any(|path| is_of(path, "p2") || path.starts_with(DELETED_PREFIX));
                sender.send((claim.is_ok(), left)).unwrap();
            });
        }
        steps.push(step);
        let waited = claimed.recv_timeout(Duration::from_millis(100));
        assert!(waited.is_err(), "a game could start at {step:?}");
    })
    .unwrap();
    assert_eq!(
        steps,
        [
            Step::Ready,
            Step::Unlisted,
            Step::Moved,
            Step::Moved,
            Step::Moved,
            Step::Unlocked
        ]
    );
    let after = claimed.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(after, (true, false));
}

#[test]
fn a_linked_folder_is_refused_and_not_followed() {
    for (n, folder) in PROFILE_FOLDERS
        .iter()
        .flat_map(|name| [(*name).to_owned(), format!("{name}/p2")])
        .enumerate()
    {
        let s = setup(&format!("linked-{n}"));
        let data = s.data();
        let real = s.outside().join("real");
        fs::rename(data.join(&folder), &real).unwrap();
        symlink(&real, data.join(&folder)).unwrap();
        let outside = tree(&s.outside());
        let error = refused(&data, "p2");
        assert!(
            matches!(&error, DeleteDataError::LinkedFolder { folder: named } if *named == folder),
            "{folder}: {error:?}"
        );
        assert!(error.to_string().contains(&folder), "{error}");
        assert_eq!(tree(&s.outside()), outside);
        assert!(is_whole(&data, "p2"));
    }

    let s = setup("linked-data");
    let link = s.0.join("link");
    symlink(s.data(), &link).unwrap();
    let before = tree(&s.data());
    let error = delete_with_data(&link, "p2").unwrap_err();
    assert!(
        matches!(error, DeleteDataError::Profiles(ProfileError::LinkedFolder)),
        "{error:?}"
    );
    assert_eq!(tree(&s.data()), before);
}

#[test]
fn a_link_among_the_profiles_files_is_removed_and_not_followed() {
    let s = setup("links-inside");
    let data = s.data();
    let outside = s.outside().join("w1/level.dat");
    let worlds = profile_data_dir(&data, "p2").join("games/com.mojang/minecraftWorlds");
    symlink(s.outside(), worlds.join("linked")).unwrap();
    symlink(&outside, worlds.join("w1/linked.dat")).unwrap();
    symlink(
        profile_data_dir(&data, "p1"),
        data.join(LOGS_DIR).join("p2/linked"),
    )
    .unwrap();
    // A locked file makes the delete unlock what it removes, which must not follow a link either.
    chflags("uchg", &worlds.join("w1/level.dat"));
    chflags("uchg", &outside);
    let others = tree_without(&data, "p2");

    delete_with_data(&data, "p2").unwrap();
    assert_eq!(tree_without(&data, "p2"), others);
    assert_eq!(fs::read(&outside).unwrap(), b"not bmac's");
    assert!(fs::metadata(&outside).unwrap().st_flags() & 0x2 != 0);
    chflags("nouchg", &outside);
}

/// A link put in a checked folder's place right before the rename.
#[test]
fn a_folder_swapped_for_a_link_leaves_what_it_points_to() {
    let s = setup("swapped");
    let data = s.data();
    let outside = tree(&s.outside());
    delete_with(&data, "p2", &mut |step| {
        if step == Step::Unlisted {
            fs::rename(
                data.join(PROFILE_DATA_DIR),
                data.join("profile-data-elsewhere"),
            )
            .unwrap();
            symlink(s.outside(), data.join(PROFILE_DATA_DIR)).unwrap();
            let logs = data.join(LOGS_DIR).join("p2");
            remove(&logs).unwrap();
            symlink(s.outside(), &logs).unwrap();
        }
    })
    .unwrap();
    assert_eq!(tree(&s.outside()), outside);
    let elsewhere = data.join("profile-data-elsewhere");
    assert!(!elsewhere.join("p2").exists());
    assert!(elsewhere.join("p1").join(WORLD).is_file());
}

/// A panic at a step stands for a kill there: it lets go of the locks and runs nothing else.
#[test]
fn a_kill_at_any_step_never_leaves_a_listed_profile_without_all_its_data() {
    for at in 0..6 {
        let s = setup(&format!("killed-{at}"));
        let data = s.data();
        let others = tree_without(&data, "p2");
        let mut step_now = None;
        let mut reached = 0;
        let killed = catch_unwind(AssertUnwindSafe(|| {
            delete_with(&data, "p2", &mut |step| {
                step_now = Some(step);
                assert!(reached != at, "killed");
                reached += 1;
            })
        }));
        assert!(killed.is_err());
        let step = step_now.unwrap();

        let is_listed = listed(&data).contains(&"p2".to_owned());
        assert_eq!(is_listed, step == Step::Ready, "{step:?}");
        if is_listed {
            assert!(is_whole(&data, "p2"), "{step:?}");
        } else {
            assert!(content::worlds(&data, "p2").is_err(), "{step:?}");
        }
        assert_eq!(listed(&data).len(), 2 + usize::from(is_listed));
        assert_eq!(create(&data, "New", None).unwrap().id(), "p4");
        assert!(content::worlds(&data, "p4").unwrap().is_empty());

        // Running the same delete again removes what the killed one had taken out.
        let again = delete_with_data(&data, "p2");
        assert_eq!(again.is_ok(), is_listed, "{step:?}: {again:?}");
        assert_eq!(listed(&data), ["p1", "p3", "p4"]);
        let left = tree(&data);
        assert!(
            !left.keys().any(|path| path.starts_with(DELETED_PREFIX)),
            "{step:?}: {left:?}"
        );
        let in_place = PROFILE_FOLDERS
            .iter()
            .filter(|folder| data.join(folder).join("p2").exists())
            .count();
        // One folder fewer for each `Moved` before the kill, which is in the third step at the earliest.
        let expected = if is_listed { 0 } else { 4 - at.clamp(1, 4) };
        assert_eq!(in_place, expected, "{step:?}");
        assert_eq!(tree_without(&data, "p2"), others, "{step:?}");
    }
}

#[test]
fn only_a_folder_a_delete_made_counts_as_a_leftover() {
    let s = setup("leftovers");
    let data = s.data();
    for name in [
        ".deleted-profile-7/logs/a.log",
        ".deleted-profile-8/profile-data/a",
        ".deleted-profile-8/logs/a.log",
        ".deleted-profile-8/game-cache/a",
        ".deleted-profile-6/profile-data/a",
        ".deleted-profile-6/.DS_Store",
        ".deleted-profile-5/.DS_Store",
    ] {
        write(&data.join(name), "left");
    }
    fs::create_dir(data.join(".deleted-profile-9")).unwrap();
    let others = [
        ".deleted-profile-x/logs/a.log",
        ".deleted-profile-/logs/a.log",
        ".deleted-profile-0/logs/a.log",
        ".deleted-profile-007/logs/a.log",
        ".deleted-profile-+5/logs/a.log",
        ".deleted-profile--5/logs/a.log",
        ".deleted-profile-5 copy/logs/a.log",
        ".deleted-profile-99999999999999999999/logs/a.log",
        "deleted-profile-5/logs/a.log",
        ".deleted-profile-10/keep.txt",
        ".deleted-profile-11/worlds/level.dat",
        ".deleted-profile-12",
        ".deleted-profile-13/.DS_Store/level.dat",
        ".deleted-profile-14/.ds_store",
        ".deleted-profile-15/.DS_Store.txt",
    ];
    for name in others {
        write(&data.join(name), "not a delete's");
    }
    // One entry a delete does not put there is enough, beside one that it does.
    write(&data.join(".deleted-profile-10/logs/a.log"), "kept");

    delete_with_data(&data, "p2").unwrap();
    for number in 5..10 {
        let left = data.join(format!(".deleted-profile-{number}"));
        assert!(!left.exists(), "{number}");
    }
    for name in others {
        assert_eq!(
            fs::read(data.join(name)).unwrap(),
            b"not a delete's",
            "{name}"
        );
    }
    assert!(data.join(".deleted-profile-10/logs/a.log").exists());
}

#[test]
fn a_link_named_as_a_leftover_stays_and_so_does_its_target() {
    let s = setup("leftover-link");
    let data = s.data();
    // What it points to looks like a leftover, so that only the link itself tells.
    let target = s.outside().join("target");
    write(&target.join("logs/a.log"), "not bmac's");
    let link = data.join(".deleted-profile-1");
    symlink(&target, &link).unwrap();
    let outside = tree(&s.outside());
    delete_with_data(&data, "p2").unwrap();
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert_eq!(tree(&s.outside()), outside);
    assert!(!profile_data_dir(&data, "p2").exists());
}

/// The look for a link comes before the open, so a link that is swapped in between meets only the open.
#[test]
fn a_folder_is_not_opened_through_a_link() {
    let s = setup("open-link");
    let data = open_folder(CWD, s.data()).unwrap();
    symlink(s.outside(), s.data().join("linked")).unwrap();
    assert!(open_folder(&data, "logs").is_ok());
    let through_link = open_folder(&data, "linked");
    assert!(through_link.is_err(), "the link was followed");
}

#[test]
fn a_plain_delete_removes_no_leftover() {
    let s = setup("plain-leftover");
    let data = s.data();
    let left = data.join(".deleted-profile-1/logs/a.log");
    write(&left, "left");
    delete(&data, "p2").unwrap();
    assert!(left.exists());
}

#[test]
fn files_locked_in_finder_are_removed() {
    let s = setup("locked-inside");
    let data = s.data();
    let level = profile_data_dir(&data, "p2").join(WORLD);
    chflags("uchg", &level);
    chflags("uchg", level.parent().unwrap());
    let others = tree_without(&data, "p2");
    delete_with_data(&data, "p2").unwrap();
    assert_eq!(tree_without(&data, "p2"), others);
    assert!(!profile_data_dir(&data, "p2").exists());
}

#[test]
fn a_folder_that_cannot_be_renamed_keeps_the_profile_with_all_its_data() {
    for (n, folder) in PROFILE_FOLDERS.into_iter().enumerate() {
        type Change = fn(&Path);
        let ways: [(&str, Change, Change); 2] = [
            (
                "locked",
                |parent| chflags("uchg", &parent.join("p2")),
                |parent| chflags("nouchg", &parent.join("p2")),
            ),
            (
                "read-only",
                |parent| mode(parent, 0o555),
                |parent| mode(parent, 0o755),
            ),
        ];
        for (way, stick, free) in ways {
            let s = setup(&format!("stuck-{way}-{n}"));
            let data = s.data();
            let parent = data.join(folder);
            stick(&parent);
            let error = refused(&data, "p2");
            assert!(matches!(error, DeleteDataError::Move(_)), "{error:?}");
            assert!(is_whole(&data, "p2"), "{way} {folder}");
            free(&parent);
            delete_with_data(&data, "p2").unwrap();
            assert!(!parent.join("p2").exists());
        }
    }
}

#[test]
fn a_profile_that_cannot_be_put_back_whole_is_not_listed_again() {
    let s = setup("not-put-back");
    let data = s.data();
    let mut moved = false;
    let error = delete_with(&data, "p2", &mut |step| {
        if step == Step::Moved && !moved {
            moved = true;
            // Something else takes the place of the worlds, and the logs cannot be renamed.
            fs::create_dir(profile_data_dir(&data, "p2")).unwrap();
            chflags("uchg", &data.join(LOGS_DIR).join("p2"));
        }
    })
    .unwrap_err();
    chflags("nouchg", &data.join(LOGS_DIR).join("p2"));
    assert!(matches!(error, DeleteDataError::NotMoved(_)), "{error:?}");
    assert_eq!(listed(&data), ["p1", "p3"]);
    assert!(is_whole(&data, "p1") && is_whole(&data, "p3"));
}

#[test]
fn a_profiles_file_that_cannot_be_written_keeps_the_data() {
    let s = setup("save-fails");
    let data = s.data();
    let before = tree(&data);
    let result = delete_with(&data, "p2", &mut |step| {
        assert_eq!(step, Step::Ready);
        mode(&data, 0o555);
    });
    mode(&data, 0o755);
    let error = result.unwrap_err();
    assert!(
        matches!(error, DeleteDataError::Profiles(ProfileError::Write(_))),
        "{error:?}"
    );
    assert!(is_whole(&data, "p2"));
    // The empty folder could not go either, and the next delete removes it.
    delete_with_data(&data, "p9").unwrap_err();
    assert_eq!(tree(&data), before);
}

/// Runs `chmod` with `args` on `path`, for what the standard library cannot set.
fn chmod(args: &[&str], path: &Path) {
    let changed = Command::new("/bin/chmod")
        .args(args)
        .arg(path)
        .status()
        .unwrap();
    assert!(changed.success());
}

fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn folders_without_the_permission_to_remove_from_them_are_removed() {
    let s = setup("no-permission");
    let data = s.data();
    let worlds = profile_data_dir(&data, "p2").join("games/com.mojang/minecraftWorlds");
    for name in ["read-only", "none", "locked/inner"] {
        write(&worlds.join(name).join("db/CURRENT"), "world");
    }
    // Outside: a folder a link points to, and a file with a second name inside.
    let outside = s.outside().join("w1");
    let shared = outside.join("level.dat");
    symlink(&outside, worlds.join("none/linked")).unwrap();
    symlink(&outside, worlds.join("linked")).unwrap();
    fs::hard_link(&shared, worlds.join("none/shared.dat")).unwrap();
    mode(&shared, 0o400);
    mode(&outside, 0o555);
    let other = profile_data_dir(&data, "p1").join(WORLD);
    mode(other.parent().unwrap(), 0o555);
    mode(&data.join(LOGS_DIR).join("p3"), 0o500);
    let others = tree_without(&data, "p2");

    mode(&worlds.join("read-only/db"), 0o555);
    mode(&worlds.join("read-only"), 0o555);
    mode(&worlds.join("none/db"), 0o000);
    mode(&worlds.join("none"), 0o000);
    // Unlocking the inner folder takes the outer one's permissions, and those take its unlocking.
    mode(&worlds.join("locked/inner"), 0o000);
    chflags("uchg", &worlds.join("locked/inner"));
    mode(&worlds.join("locked"), 0o000);
    chflags("uchg", &worlds.join("locked"));

    delete_with_data(&data, "p2").unwrap();
    assert_eq!(listed(&data), ["p1", "p3"]);
    assert_eq!(tree_without(&data, "p2"), others);
    assert_eq!(mode_of(&outside), 0o555);
    assert_eq!(mode_of(&shared), 0o400);
    assert_eq!(fs::read(&shared).unwrap(), b"not bmac's");
    assert_eq!(mode_of(other.parent().unwrap()), 0o555);
    assert_eq!(mode_of(&data.join(LOGS_DIR).join("p3")), 0o500);
}

#[test]
fn a_leftover_without_the_permission_to_remove_from_it_goes_with_the_next_delete() {
    let s = setup("no-permission-leftover");
    let data = s.data();
    let left = data.join(".deleted-profile-1");
    let world = left.join(PROFILE_DATA_DIR).join(WORLD);
    write(&world, "world");
    mode(world.parent().unwrap(), 0o000);
    delete_with_data(&data, "p2").unwrap();
    assert!(!left.exists());
}

#[test]
fn files_that_cannot_be_removed_are_an_error_and_go_with_the_next_delete() {
    let s = setup("stays");
    let data = s.data();
    let others = tree_without(&data, "p2");
    let world = profile_data_dir(&data, "p2").join(WORLD);
    // An access list is neither a lock nor a permission bit, and stops the folder's owner too.
    chmod(
        &["+a", "everyone deny delete_child"],
        world.parent().unwrap(),
    );
    chmod(&["+a", "everyone deny delete"], &world);
    let error = delete_with_data(&data, "p2").unwrap_err();
    assert!(matches!(error, DeleteDataError::Leftover(_)), "{error:?}");
    let text = error.to_string();
    assert!(!text.contains(&*data.to_string_lossy()), "{text}");
    assert_eq!(listed(&data), ["p1", "p3"]);

    // Another delete does not mix its files with the ones that stay, and is not stopped by them.
    let left = data
        .join(".deleted-profile-1")
        .join(PROFILE_DATA_DIR)
        .join(WORLD);
    assert_eq!(fs::read(&left).unwrap(), b"world of p2");
    delete_with_data(&data, "p1").unwrap();
    assert!(left.exists());
    chmod(&["-RN"], &data.join(".deleted-profile-1"));
    let error = delete_with_data(&data, "p2").unwrap_err();
    assert!(
        matches!(
            error,
            DeleteDataError::Profiles(ProfileError::UnknownId { .. })
        ),
        "{error:?}"
    );
    let mut expected = others;
    expected.retain(|path, _| !is_of(path, "p1"));
    assert_eq!(tree_without(&data, "p1"), expected);
}

#[test]
fn deletes_at_once_each_take_only_their_own_profile() {
    for round in 0..10 {
        let s = setup(&format!("at-once-{round}"));
        let data = s.data();
        let results: Vec<_> = thread::scope(|scope| {
            let threads: Vec<_> = ["p1", "p2", "p2", "p3"]
                .into_iter()
                .map(|id| {
                    let data = &data;
                    (id, scope.spawn(move || delete_with_data(data, id)))
                })
                .collect();
            threads
                .into_iter()
                .map(|(id, thread)| (id, thread.join().unwrap()))
                .collect()
        });
        let left = listed(&data);
        assert_eq!(left.len(), 1, "{results:?}");
        assert_eq!(
            results.iter().filter(|(_, result)| result.is_ok()).count(),
            2
        );
        for (id, result) in &results {
            if let Err(error) = result {
                let expected = if left[0] == *id {
                    matches!(error, DeleteDataError::Profiles(ProfileError::LastProfile))
                } else {
                    matches!(
                        error,
                        DeleteDataError::Profiles(ProfileError::UnknownId { .. })
                    )
                };
                assert!(expected, "{id}: {error:?}");
            }
        }
        for id in ["p1", "p2", "p3"] {
            assert_eq!(is_whole(&data, id), left[0] == id, "{id}");
            assert_eq!(profile_data_dir(&data, id).exists(), left[0] == id, "{id}");
        }
    }
}

#[test]
fn a_duplicate_of_a_profile_being_deleted_is_whole_or_refused() {
    let world = |data: &Path, id: &str| fs::read(profile_data_dir(data, id).join(WORLD)).ok();

    // The delete is first, and the duplicate waits for it.
    let s = setup("before-duplicate");
    let data = s.data();
    thread::scope(|scope| {
        let mut copy = None;
        delete_with(&data, "p2", &mut |step| {
            if step == Step::Ready {
                copy = Some(scope.spawn(|| duplicate(&data, "p2")));
                thread::sleep(Duration::from_millis(100));
            }
        })
        .unwrap();
        let error = copy.unwrap().join().unwrap().unwrap_err();
        assert!(
            matches!(&error, DuplicateError::Profiles(ProfileError::UnknownId { id }) if id == "p2"),
            "{error:?}"
        );
    });
    assert_eq!(listed(&data), ["p1", "p3"]);
    assert!(!profile_data_dir(&data, "p4").exists());

    for round in 0..20 {
        let s = setup(&format!("beside-duplicate-{round}"));
        let data = s.data();
        let (copy, new) = thread::scope(|scope| {
            let copy = scope.spawn(|| duplicate(&data, "p2"));
            let new = scope.spawn(|| create(&data, "New", None).unwrap());
            if round % 2 == 0 {
                thread::sleep(Duration::from_millis(round));
            }
            delete_with_data(&data, "p2").unwrap();
            (copy.join().unwrap(), new.join().unwrap())
        });
        assert!(!listed(&data).contains(&"p2".to_owned()));
        assert!(!profile_data_dir(&data, "p2").exists());
        assert!(listed(&data).contains(&new.id().to_owned()));
        match copy {
            Ok(copy) => assert_eq!(world(&data, copy.id()).unwrap(), b"world of p2"),
            Err(error) => {
                assert!(
                    matches!(&error, DuplicateError::Profiles(ProfileError::UnknownId { id }) if id == "p2"),
                    "{error:?}"
                );
                assert_eq!(listed(&data).len(), 3);
            }
        }
    }
}

#[test]
fn an_import_beside_a_delete_reaches_no_other_profile() {
    for round in 0..20 {
        let s = setup(&format!("beside-import-{round}"));
        let data = s.data();
        let file = s.0.join("new.mcworld");
        fs::write(&file, world_zip("", "New World")).unwrap();
        let others = tree_without(&data, "p2");
        thread::scope(|scope| {
            let import = scope.spawn(|| content::import(&data, "p2", &file));
            if round % 2 == 0 {
                thread::sleep(Duration::from_millis(round));
            }
            delete_with_data(&data, "p2").unwrap();
            let _ = import.join().unwrap();
        });
        assert_eq!(listed(&data), ["p1", "p3"]);
        assert!(!profile_data_dir(&data, "p2").exists());
        assert_eq!(tree_without(&data, "p2"), others);
    }
}

/// Each round of permissions opens one of these folders, as it can unlock only what the folders around it let it reach.
#[test]
fn a_delete_gives_up_after_a_fixed_number_of_permission_rounds() {
    let s = setup("rounds");
    let data = s.data();
    let mut closed = vec![profile_data_dir(&data, "p2").join("closed")];
    for _ in 0..PERMISSION_ROUNDS {
        closed.push(closed[closed.len() - 1].join("closed"));
    }
    let others = tree_without(&data, "p2");
    write(&closed[closed.len() - 1].join("level.dat"), "world");
    for folder in closed.iter().rev() {
        mode(folder, 0o000);
        chflags("uchg", folder);
    }

    let error = delete_with_data(&data, "p2").unwrap_err();
    assert!(matches!(error, DeleteDataError::Leftover(_)), "{error:?}");
    assert_eq!(listed(&data), ["p1", "p3"]);
    // The next delete goes on where this one stopped.
    delete_with_data(&data, "p2").unwrap_err();
    assert_eq!(tree_without(&data, "p2"), others);
    assert!(!data.join(".deleted-profile-1").exists());
}

/// A small disk image, attached until this is dropped.
struct Volume {
    /// Attached images are told apart by this path, as the number of a `/dev` entry goes to another image later.
    image: PathBuf,
}

impl Volume {
    /// Makes an image in the folder `folder` and mounts it at the folder `at`, with a locked file in a read-only folder
    /// on it. `None` where `hdiutil` cannot attach an image, in a sandbox for example, which is then said on stderr.
    fn mount(folder: &Path, at: &Path) -> Option<Self> {
        static LEFT_OVER: Once = Once::new();
        LEFT_OVER.call_once(detach_left_over);
        if !can_attach(folder) {
            return None;
        }
        // Before anything is attached, so that a failure below detaches it. Making the image attaches it for a moment.
        let volume = Self {
            image: folder.join("volume.dmg"),
        };
        let made = Command::new("/usr/bin/hdiutil")
            .args(["create", "-quiet", "-size", "4m", "-fs", "HFS+"])
            .args(["-layout", "NONE", "-volname", "bmac-test"])
            .arg(&volume.image)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        fs::create_dir_all(at).unwrap();
        let attached = Command::new("/usr/bin/hdiutil")
            .args(["attach", "-nobrowse", "-noautoopen", "-mountpoint"])
            .args([at, &volume.image])
            .output()
            .unwrap();
        assert!(attached.status.success(), "{attached:?}");
        let device = |path: &Path| fs::metadata(path).unwrap().st_dev();
        assert_ne!(device(at), device(folder), "not mounted: {attached:?}");
        write(&at.join("backup/level.dat"), "another volume's");
        chflags("uchg", &at.join("backup/level.dat"));
        mode(&at.join("backup"), 0o555);
        Some(volume)
    }

    fn assert_untouched(at: &Path) {
        let file = at.join("backup/level.dat");
        assert_eq!(fs::read(&file).unwrap(), b"another volume's");
        assert!(fs::metadata(&file).unwrap().st_flags() & 0x2 != 0);
        assert_eq!(mode_of(&at.join("backup")), 0o555);
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        detach(&self.image);
    }
}

/// Attaches an empty image, which needs no file system and no place to mount it. Nothing but this may skip a test: where
/// it works, whatever fails later is a real failure.
fn can_attach(folder: &Path) -> bool {
    let empty = Volume {
        image: folder.join("empty.img"),
    };
    let file = fs::File::create(&empty.image).unwrap();
    file.set_len(4 << 20).unwrap();
    let attached = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nomount"])
        .args(["-imagekey", "diskimage-class=CRawDiskImage"])
        .arg(&empty.image)
        .output();
    let works = matches!(&attached, Ok(output) if output.status.success());
    if !works {
        // Not `eprintln!`, whose output the test harness keeps to itself when a test passes.
        let _ = writeln!(
            io::stderr(),
            "SKIPPED a test that needs a disk image, as hdiutil cannot attach one here: {attached:?}"
        );
    }
    works
}

/// Every attached disk image with its first `/dev` entry, the image's own, or `None` when `hdiutil` does not say.
fn attached_images() -> Option<Vec<(PathBuf, String)>> {
    let info = Command::new("/usr/bin/hdiutil").arg("info").output().ok()?;
    if !info.status.success() {
        return None;
    }
    let mut images = Vec::new();
    let mut image = None;
    for line in String::from_utf8_lossy(&info.stdout).lines() {
        if let Some(("image-path", path)) = line
            .split_once(" : ")
            .map(|(key, value)| (key.trim_end(), value))
        {
            image = Some(PathBuf::from(path));
        } else if line.starts_with("/dev/disk")
            && let Some(image) = image.take()
        {
            let device = line.split_whitespace().next().unwrap().to_owned();
            images.push((image, device));
        }
    }
    Some(images)
}

fn detach(image: &Path) {
    for _ in 0..20 {
        // Looked up each time: once it is detached, its `/dev` entry can be another image's.
        let Some(images) = attached_images() else {
            continue;
        };
        let Some((_, device)) = images.iter().find(|(attached, _)| attached == image) else {
            return;
        };
        let detached = Command::new("/usr/bin/hdiutil")
            .args(["detach", "-quiet", device])
            .status();
        if !detached.is_ok_and(|status| status.success()) {
            // What `hdiutil` refuses to do once a folder above the volume has another name.
            let _ = Command::new("/sbin/umount").arg(device).status();
            thread::sleep(Duration::from_millis(100));
        }
    }
    let _ = writeln!(io::stderr(), "{} may still be attached", image.display());
}

/// Detaches the images of runs that were killed before they could.
fn detach_left_over() {
    for (image, _) in attached_images().unwrap_or_default() {
        if is_left_over(&image) {
            detach(&image);
        }
    }
}

/// Whether `image` is right in a folder that [`setup`] made in a process that is gone. A process with the number of a
/// gone one keeps the image attached, which is the safe side.
fn is_left_over(image: &Path) -> bool {
    let Some(folder) = image.parent() else {
        return false;
    };
    let pid = folder
        .file_name()
        .and_then(|name| name.to_str()?.strip_prefix(TEST_PREFIX)?.split_once('-'))
        .filter(|(pid, _)| pid.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|(pid, _)| Pid::from_raw(pid.parse().ok()?));
    folder.parent() == fs::canonicalize(std::env::temp_dir()).ok().as_deref()
        && pid.is_some_and(|pid| test_kill_process(pid) == Err(Errno::SRCH))
}

#[test]
fn only_the_image_of_a_run_that_is_gone_is_detached_as_left_over() {
    let mut gone = Command::new("/usr/bin/true").spawn().unwrap();
    gone.wait().unwrap();
    let gone = gone.id();
    let own = std::process::id();
    let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    assert!(is_left_over(
        &temp.join(format!("{TEST_PREFIX}{gone}-volume/volume.dmg"))
    ));
    for other in [
        format!("{TEST_PREFIX}{own}-volume/volume.dmg"),
        // Another user's process, always there.
        format!("{TEST_PREFIX}1-volume/volume.dmg"),
        format!("{TEST_PREFIX}{gone}/volume.dmg"),
        format!("{TEST_PREFIX}{gone}x-volume/volume.dmg"),
        format!("{TEST_PREFIX}-{gone}-volume/volume.dmg"),
        format!("{TEST_PREFIX}0-volume/volume.dmg"),
        format!("bmac-other-{gone}-volume/volume.dmg"),
        format!("{TEST_PREFIX}{gone}-volume/data/volume.dmg"),
        format!("{TEST_PREFIX}{gone}-volume/../volume.dmg"),
        format!("{TEST_PREFIX}{gone}-volume.dmg"),
        format!("/Volumes/{TEST_PREFIX}{gone}-volume/volume.dmg"),
    ] {
        assert!(!is_left_over(&temp.join(&other)), "{other}");
    }

    let folder = |name: String| {
        let folder = temp.join(name);
        fs::create_dir(&folder).unwrap();
        Scratch(folder)
    };
    let left = folder(format!("{TEST_PREFIX}{gone}-volume-left"));
    let running = folder(format!("{TEST_PREFIX}{own}-volume-running"));
    let other = folder(format!("bmac-other-{gone}-volume"));
    let mount = |s: &Scratch| Volume::mount(&s.0, &s.0.join("at"));
    let Some(left_volume) = mount(&left) else {
        return;
    };
    let running_volume = mount(&running).unwrap();
    let other_volume = mount(&other).unwrap();

    detach_left_over();
    let attached: Vec<_> = attached_images()
        .unwrap()
        .into_iter()
        .map(|(image, _)| image)
        .collect();
    assert!(!attached.contains(&left_volume.image), "{attached:?}");
    for (s, volume) in [(&running, &running_volume), (&other, &other_volume)] {
        assert!(attached.contains(&volume.image), "{attached:?}");
        Volume::assert_untouched(&s.0.join("at"));
    }
}

#[test]
fn a_profile_with_another_volume_mounted_in_it_is_refused_until_it_is_ejected() {
    let s = setup("volume");
    let data = s.data();
    let folder = format!("{PROFILE_DATA_DIR}/p2/games/com.mojang/minecraftWorlds/w2");
    let at = data.join(&folder);
    let Some(volume) = Volume::mount(&s.0, &at) else {
        return;
    };
    let before = fs::read(data.join(PROFILES_FILE)).unwrap();

    let error = delete_with_data(&data, "p2").unwrap_err();
    assert!(matches!(error, DeleteDataError::Move(_)), "{error:?}");
    let text = error.to_string();
    assert!(text.contains(&folder), "{text}");
    assert!(!text.contains(&*data.to_string_lossy()), "{text}");
    Volume::assert_untouched(&at);
    assert!(is_whole(&data, "p2"));
    assert_eq!(fs::read(data.join(PROFILES_FILE)).unwrap(), before);
    assert!(!data.join(".deleted-profile-1").exists());

    // Another profile's delete has nothing to do with it.
    delete_with_data(&data, "p3").unwrap();
    Volume::assert_untouched(&at);
    drop(volume);
    delete_with_data(&data, "p2").unwrap();
    assert_eq!(listed(&data), ["p1"]);
    assert!(!profile_data_dir(&data, "p2").exists());
}

/// Nothing can look into the folder around the volume until the delete changes that folder's permissions.
#[test]
fn a_volume_behind_a_closed_folder_is_never_emptied() {
    let s = setup("volume-hidden");
    let data = s.data();
    let closed = profile_data_dir(&data, "p2").join("closed");
    let Some(volume) = Volume::mount(&s.0, &closed.join("w2")) else {
        return;
    };
    mode(&closed, 0o000);

    let error = delete_with_data(&data, "p2").unwrap_err();
    assert!(matches!(error, DeleteDataError::Leftover(_)), "{error:?}");
    let text = error.to_string();
    assert!(!text.contains(&*data.to_string_lossy()), "{text}");
    let left = data.join(".deleted-profile-1");
    let at = left.join(PROFILE_DATA_DIR).join("closed/w2");
    Volume::assert_untouched(&at);
    delete_with_data(&data, "p3").unwrap();
    Volume::assert_untouched(&at);

    drop(volume);
    delete_with_data(&data, "p2").unwrap_err();
    assert!(!left.exists());
}
