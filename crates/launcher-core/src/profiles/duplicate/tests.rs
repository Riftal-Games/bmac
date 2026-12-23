use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::os::macos::fs::MetadataExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::*;
use crate::content::fixture::FakeGame;
use crate::content::{self, ContentError};
use crate::paths::{PROFILE_DATA_DIR, profile_data_dir};
use crate::profiles::{PROFILES_FILE, create, delete, set_version};

const COM_MOJANG: &str = "games/com.mojang";

/// What [`fill`] puts under `games/com.mojang/` that a duplicate copies, but for the options.
const CONTENT: [(&str, &str); 10] = [
    ("minecraftWorlds/w1/level.dat", "level one"),
    ("minecraftWorlds/w1/levelname.txt", "World One"),
    ("minecraftWorlds/w1/db/000005.ldb", "blocks"),
    ("minecraftWorlds/w1/db/CURRENT", "MANIFEST-000004\n"),
    ("minecraftWorlds/w2/level.dat", "level two"),
    ("resource_packs/r1/manifest.json", "{}"),
    ("behavior_packs/b1/scripts/main.js", "// script"),
    ("development_resource_packs/dr1/manifest.json", "{ }"),
    ("development_behavior_packs/db1/manifest.json", "{  }"),
    ("minecraftpe/global_resource_packs.json", "[]"),
];

const OPTIONS: &str = "gfx_gamma:0.5\nlast_xuid:123\ngame_haseverloggedintoxbl:1\naudio_main:1\n";
const COPIED_OPTIONS: &str = "gfx_gamma:0.5\naudio_main:1\n";

/// What [`fill`] puts in the profile's folder that a duplicate must leave out.
const LEFT_OUT: [&str; 9] = [
    "xal/session.json",
    "token.dat",
    "minecraftpe/options.txt",
    "games/token.dat",
    "games/com.mojang/ud1.dat",
    "games/com.mojang/minecraftpe/clientId.txt",
    "games/com.mojang/minecraftpe/session/options.txt",
    "games/com.mojang/logs/log.txt",
    "games/minecraftWorlds/w9/level.dat",
];

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-duplicate-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn played() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

/// Gives the profile `id` everything in [`CONTENT`] and [`LEFT_OUT`], and [`OPTIONS`].
fn fill(data: &Path, id: &str) {
    let profile = profile_data_dir(data, id);
    let game = profile.join(COM_MOJANG);
    for (file, text) in CONTENT {
        write(&game.join(file), text);
    }
    fs::create_dir(game.join("minecraftWorlds/w1/resource_packs")).unwrap();
    write(&game.join("minecraftpe/options.txt"), OPTIONS);
    for file in LEFT_OUT {
        write(&profile.join(file), "not for a copy");
    }
    fs::File::open(game.join("minecraftWorlds/w1/level.dat"))
        .unwrap()
        .set_modified(played())
        .unwrap();
}

/// A data folder with the profiles `p1`, empty, and `p2`, filled.
fn setup(test: &str) -> PathBuf {
    let data = scratch(test);
    create(&data, "Survival", Some("1.26.71.1")).unwrap();
    fill(&data, "p2");
    data
}

/// Every entry under `folder` by its path from there: a folder as `None`, a file as its bytes and time.
fn tree(folder: &Path) -> BTreeMap<String, Option<(Vec<u8>, SystemTime)>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            let holds = if kind.is_file() {
                let modified = entry.metadata().unwrap().modified().unwrap();
                Some((fs::read(&path).unwrap(), modified))
            } else {
                None
            };
            if kind.is_dir() {
                waiting.push(path.clone());
            }
            let name = path.strip_prefix(folder).unwrap().to_str().unwrap();
            found.insert(name.to_owned(), holds);
        }
    }
    found
}

/// Checks that the profile `id` holds all [`fill`] gave its source that a duplicate copies, and nothing else.
fn assert_is_copy(data: &Path, id: &str) {
    let profile = profile_data_dir(data, id);
    let files: BTreeMap<String, String> = tree(&profile)
        .into_iter()
        .filter_map(|(path, file)| Some((path, String::from_utf8(file?.0).unwrap())))
        .collect();
    let expected = CONTENT
        .into_iter()
        .chain([("minecraftpe/options.txt", COPIED_OPTIONS)])
        .map(|(path, text)| (format!("{COM_MOJANG}/{path}"), text.to_owned()))
        .collect();
    assert_eq!(files, expected);
    assert!(
        profile
            .join(COM_MOJANG)
            .join("minecraftWorlds/w1/resource_packs")
            .is_dir()
    );
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn listed(data: &Path) -> Vec<String> {
    let profiles = list(data).unwrap();
    profiles
        .iter()
        .map(|profile| profile.id().to_owned())
        .collect()
}

fn worlds(data: &Path, id: &str) -> Vec<String> {
    let worlds = content::worlds(data, id).unwrap();
    worlds.iter().map(|world| world.id().to_owned()).collect()
}

/// Duplicates `p2`, checks that it fails and leaves the profiles and their data as they were, and returns why.
fn refused(data: &Path, reached: &mut dyn FnMut(Step)) -> DuplicateError {
    let profiles = fs::read(data.join(PROFILES_FILE)).unwrap();
    let folders = names_in(&data.join(PROFILE_DATA_DIR));
    let error = duplicate_with(data, "p2", reached).unwrap_err();
    assert_eq!(fs::read(data.join(PROFILES_FILE)).unwrap(), profiles);
    assert_eq!(names_in(&data.join(PROFILE_DATA_DIR)), folders, "{error}");
    let text = error.to_string();
    assert!(!text.contains(&*data.to_string_lossy()), "{text}");
    error
}

#[test]
fn only_the_worlds_packs_and_options_are_copied_and_the_source_stays_as_it_is() {
    let data = setup("content");
    let source = profile_data_dir(&data, "p2");
    let before = tree(&source);

    let copy = duplicate(&data, "p2").unwrap();
    assert_eq!((copy.id(), copy.name()), ("p3", "Survival copy"));
    assert_eq!(copy.version(), Some("1.26.71.1"));
    assert_is_copy(&data, "p3");
    assert_eq!(tree(&source), before);
    assert_eq!(names_in(&data.join(PROFILE_DATA_DIR)), ["p2", "p3"]);

    let worlds = content::worlds(&data, "p3").unwrap();
    assert_eq!(worlds, content::worlds(&data, "p2").unwrap());
    let one = worlds.iter().find(|world| world.id() == "w1").unwrap();
    assert_eq!(one.last_played(), Some(1_700_000_000));
}

#[test]
fn a_change_to_the_copy_does_not_reach_the_source() {
    let data = setup("apart");
    duplicate(&data, "p2").unwrap();
    let file =
        |id| profile_data_dir(&data, id).join("games/com.mojang/minecraftWorlds/w1/level.dat");
    fs::write(file("p3"), "played on").unwrap();
    assert_eq!(fs::read(file("p2")).unwrap(), b"level one");
}

#[test]
fn a_link_or_a_pipe_in_the_source_is_refused_and_not_followed() {
    let outside = scratch("links-outside");
    write(&outside.join("secret/level.dat"), "not the profile's");
    let link = |target: PathBuf| move |at: &Path| symlink(&target, at).unwrap();
    let folder = || link(outside.join("secret"));
    let file = || link(outside.join("secret/level.dat"));
    let pipe = |at: &Path| {
        let made = Command::new("/usr/bin/mkfifo").arg(at).status().unwrap();
        assert!(made.success());
    };
    type Make = Box<dyn Fn(&Path)>;
    let cases: [(&str, Make); 7] = [
        ("minecraftWorlds/linked", Box::new(folder())),
        ("minecraftWorlds/w1/db/linked", Box::new(folder())),
        ("minecraftWorlds/w1/linked.ldb", Box::new(file())),
        ("resource_packs/linked", Box::new(folder())),
        (
            "behavior_packs/b1/dangling",
            Box::new(link("/nowhere/at/all".into())),
        ),
        ("minecraftWorlds/w1/pipe", Box::new(pipe)),
        ("minecraftpe/options.txt", Box::new(file())),
    ];
    for (n, (at, make)) in cases.into_iter().enumerate() {
        let data = setup(&format!("links-{n}"));
        let path = profile_data_dir(&data, "p2").join(COM_MOJANG).join(at);
        let _ = fs::remove_file(&path);
        make(&path);
        let error = refused(&data, &mut |_| {});
        assert!(
            matches!(&error, DuplicateError::Copy(CopyError::Uncopyable { item }) if item == at),
            "{at}: {error:?}"
        );
        assert!(error.to_string().contains(at), "{error}");
    }
}

#[test]
fn a_linked_folder_on_the_way_to_the_content_is_refused() {
    for (n, (at, label)) in [
        ("", "profile-data"),
        ("p2", "profile"),
        ("p2/games", "games"),
        ("p2/games/com.mojang", "com.mojang"),
        ("p2/games/com.mojang/minecraftWorlds", "minecraftWorlds"),
        ("p2/games/com.mojang/minecraftpe", "minecraftpe"),
    ]
    .into_iter()
    .enumerate()
    {
        let data = setup(&format!("linked-way-{n}"));
        let folder: PathBuf = data.join(PROFILE_DATA_DIR).join(at).components().collect();
        let real = data.join("real");
        fs::rename(&folder, &real).unwrap();
        symlink(&real, &folder).unwrap();
        let error = refused(&data, &mut |_| {});
        assert!(
            matches!(
                &error,
                DuplicateError::Copy(CopyError::Content(ContentError::LinkedFolder { folder }))
                    if *folder == label
            ),
            "{at}: {error:?}"
        );
    }
}

#[test]
fn a_copy_that_fails_halfway_leaves_no_profile_and_no_folder() {
    let data = setup("halfway");
    let file =
        profile_data_dir(&data, "p2").join("games/com.mojang/behavior_packs/b1/manifest.json");
    write(&file, "{}");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let mut copied = 0;
    let error = refused(&data, &mut |_| copied += 1);
    assert!(copied > 0, "nothing was copied before the failure");
    assert!(
        matches!(
            error,
            DuplicateError::Copy(CopyError::Content(ContentError::Read(_)))
        ),
        "{error:?}"
    );
    assert_eq!(listed(&data), ["p1", "p2"]);

    fs::remove_file(&file).unwrap();
    assert_eq!(duplicate(&data, "p2").unwrap().id(), "p3");
    assert_is_copy(&data, "p3");
}

/// Whether Finder shows the file or folder as locked.
fn locked(path: &Path) -> bool {
    fs::symlink_metadata(path).unwrap().st_flags() & 0x2 != 0
}

fn chflags(flag: &str, path: &Path) {
    let changed = Command::new("/usr/bin/chflags")
        .arg(flag)
        .arg(path)
        .status()
        .unwrap();
    assert!(changed.success());
}

#[test]
fn a_locked_file_is_copied_unlocked_and_never_keeps_a_failed_copy_on_the_disk() {
    let data = setup("locked");
    let game = profile_data_dir(&data, "p2").join(COM_MOJANG);
    let level = game.join("minecraftWorlds/w1/level.dat");
    chflags("uchg", &level);
    let link = game.join("behavior_packs/linked");
    symlink("/nowhere", &link).unwrap();
    for _ in 0..2 {
        refused(&data, &mut |_| {});
    }

    fs::remove_file(&link).unwrap();
    duplicate(&data, "p2").unwrap();
    assert_is_copy(&data, "p3");
    let copy = profile_data_dir(&data, "p3").join("games/com.mojang/minecraftWorlds/w1/level.dat");
    assert_eq!(fs::metadata(&copy).unwrap().modified().unwrap(), played());
    fs::write(&copy, "played on").unwrap();
    assert!(locked(&level), "the source was unlocked");
    assert_eq!(fs::read(&level).unwrap(), b"level one");
    chflags("nouchg", &level);
}

#[test]
fn a_leftover_copy_with_locked_files_goes_with_the_next_duplicate() {
    let data = setup("locked-leftover");
    let outside = data.join("outside");
    write(&outside, "not the copy's");
    chflags("uchg", &outside);
    let left = data
        .join(PROFILE_DATA_DIR)
        .join(".duplicate-0123456789abcdef");
    let file = left.join("profile/games/level.dat");
    write(&file, "old");
    symlink(&outside, left.join("profile/linked")).unwrap();
    chflags("uchg", &file);
    chflags("uchg", file.parent().unwrap());

    duplicate(&data, "p2").unwrap();
    assert_eq!(names_in(&data.join(PROFILE_DATA_DIR)), ["p2", "p3"]);
    assert!(locked(&outside), "a link in the leftover was followed");
    chflags("nouchg", &outside);
}

#[test]
fn a_folder_that_cannot_be_moved_aside_costs_only_its_id() {
    let old = "games/com.mojang/minecraftWorlds/old/level.dat";
    type Stick = fn(&Path);
    let ways: [(&str, Stick, Stick); 2] = [
        (
            "locked",
            |stuck| chflags("uchg", stuck),
            |stuck| chflags("nouchg", stuck),
        ),
        (
            "read-only",
            |stuck| {
                let all = stuck.parent().unwrap();
                fs::set_permissions(all, fs::Permissions::from_mode(0o555)).unwrap();
            },
            |stuck| {
                let all = stuck.parent().unwrap();
                fs::set_permissions(all, fs::Permissions::from_mode(0o755)).unwrap();
            },
        ),
    ];
    for (name, stick, free) in ways {
        let data = setup(&format!("stuck-{name}"));
        let stuck = profile_data_dir(&data, "p3");
        write(&stuck.join(old), "old world");
        stick(&stuck);
        assert_eq!(create(&data, "New", None).unwrap().id(), "p4", "{name}");
        assert_eq!(duplicate(&data, "p1").unwrap().id(), "p5", "{name}");
        if name == "locked" {
            assert_eq!(duplicate(&data, "p2").unwrap().id(), "p6");
            assert_is_copy(&data, "p6");
        }
        free(&stuck);
        assert_eq!(create(&data, "Later", None).unwrap().version(), None);
        assert!(!listed(&data).contains(&"p3".to_owned()), "{name}");
        assert!(worlds(&data, "p4").is_empty());
        assert_eq!(fs::read(stuck.join(old)).unwrap(), b"old world");
    }
}

#[test]
fn a_profile_can_be_made_without_a_usable_folder_for_its_data_but_not_blindly() {
    let data = scratch("no-folder");
    let all = data.join(PROFILE_DATA_DIR);
    fs::write(&all, "a file").unwrap();
    assert_eq!(create(&data, "New", None).unwrap().id(), "p2");
    fs::remove_file(&all).unwrap();

    // What has the new profile's place cannot be told.
    fs::create_dir(&all).unwrap();
    fs::set_permissions(&all, fs::Permissions::from_mode(0o000)).unwrap();
    let created = create(&data, "New", None);
    fs::set_permissions(&all, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        matches!(created, Err(ProfileError::Write(_))),
        "{created:?}"
    );
}

#[test]
fn a_wait_for_the_profiles_ends_and_leaves_no_copy() {
    let data = setup("lock-held");
    let held = Lock::take(&data).unwrap();
    let start = Instant::now();
    thread::scope(|scope| {
        scope.spawn(|| {
            let error = refused(&data, &mut |_| {});
            assert!(
                matches!(&error, DuplicateError::Profiles(ProfileError::Write(why))
                    if why.kind() == std::io::ErrorKind::TimedOut),
                "{error:?}"
            );
            assert!(error.to_string().contains("10 seconds"), "{error}");
            drop(launch::claim(&data).unwrap());
        });
        scope.spawn(|| {
            let created = create(&data, "New", None);
            assert!(
                matches!(created, Err(ProfileError::Write(_))),
                "{created:?}"
            );
        });
    });
    assert!(start.elapsed() >= Duration::from_secs(10));
    drop(held);
    assert_eq!(duplicate(&data, "p2").unwrap().id(), "p3");
}

#[test]
fn a_profile_that_cannot_be_written_takes_its_folder_with_it() {
    let data = setup("save-fails");
    let mode = |mode| fs::set_permissions(&data, fs::Permissions::from_mode(mode)).unwrap();
    let mut placed = false;
    let error = refused(&data, &mut |step| {
        if step == Step::Placed {
            placed = profile_data_dir(&data, "p3").is_dir();
            mode(0o555);
        }
    });
    mode(0o755);
    assert!(placed);
    assert!(
        matches!(error, DuplicateError::Profiles(ProfileError::Write(_))),
        "{error:?}"
    );
}

#[test]
fn a_source_that_changes_while_it_is_copied_is_refused() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 6] = [
        ("grown", |world| {
            fs::write(world.join("level.dat"), "level one, longer").unwrap()
        }),
        ("rewritten", |world| {
            let level = world.join("level.dat");
            fs::write(&level, "LEVEL ONE").unwrap();
            fs::File::open(&level)
                .unwrap()
                .set_modified(played())
                .unwrap();
        }),
        ("replaced", |world| {
            fs::write(world.join("new"), "blocks").unwrap();
            fs::rename(world.join("new"), world.join("db/000005.ldb")).unwrap();
        }),
        ("file-gone", |world| {
            fs::remove_file(world.join("db/CURRENT")).unwrap()
        }),
        ("file-added", |world| {
            fs::write(world.join("db/000006.ldb"), "more").unwrap()
        }),
        ("world-gone", |world| fs::remove_dir_all(world).unwrap()),
    ];
    for (name, change) in changes {
        for at in [Step::FileCopied, Step::AllCopied] {
            let data = setup(&format!("changed-{name}-{at:?}"));
            let world = profile_data_dir(&data, "p2").join("games/com.mojang/minecraftWorlds/w1");
            // Worlds are copied before the packs, so the last file of all is a change after the world was read.
            let mut files = 0;
            let error = refused(&data, &mut |step| {
                files += usize::from(step == Step::FileCopied);
                if step == at && (at == Step::AllCopied || files == CONTENT.len()) {
                    change(&world);
                }
            });
            assert!(
                matches!(error, DuplicateError::Copy(CopyError::Changed)),
                "{name} {at:?}: {error:?}"
            );
        }
    }
}

#[test]
fn a_profile_without_content_duplicates_without_a_data_folder() {
    let data = scratch("no-data");
    create(&data, "Survival", None).unwrap();
    assert_eq!(duplicate(&data, "p2").unwrap().id(), "p3");
    assert!(!data.join(PROFILE_DATA_DIR).exists());

    write(&profile_data_dir(&data, "p2").join("xal/session.json"), "s");
    assert_eq!(duplicate(&data, "p2").unwrap().id(), "p4");
    assert_eq!(names_in(&data.join(PROFILE_DATA_DIR)), ["p2"]);
}

#[test]
fn a_folder_already_in_the_new_profiles_place_is_moved_aside_whole() {
    let old = "games/com.mojang/minecraftWorlds/old/level.dat";
    for (n, source) in [Some("p2"), Some("p1"), None].into_iter().enumerate() {
        let data = setup(&format!("leftover-{n}"));
        write(&profile_data_dir(&data, "p3").join(old), "old world");
        write(&profile_data_dir(&data, "p3").join("xal/token"), "sign-in");

        let new = match source {
            Some(id) => duplicate(&data, id).unwrap(),
            None => create(&data, "New", None).unwrap(),
        };
        assert_eq!(new.id(), "p3");
        if source == Some("p2") {
            assert_is_copy(&data, "p3");
        } else {
            assert!(worlds(&data, "p3").is_empty());
            assert!(!profile_data_dir(&data, "p3").exists());
        }
        let names = names_in(&data.join(PROFILE_DATA_DIR));
        let aside: Vec<_> = names
            .iter()
            .filter(|name| name.starts_with("aside-p3-"))
            .collect();
        assert_eq!(aside.len(), 1, "{names:?}");
        let aside = data.join(PROFILE_DATA_DIR).join(aside[0]);
        assert_eq!(fs::read(aside.join(old)).unwrap(), b"old world");
        assert_eq!(fs::read(aside.join("xal/token")).unwrap(), b"sign-in");
    }
}

#[test]
fn a_link_in_the_new_profiles_place_is_moved_aside_and_not_followed() {
    let data = setup("leftover-link");
    let elsewhere = scratch("leftover-link-elsewhere");
    symlink(&elsewhere, profile_data_dir(&data, "p3")).unwrap();
    duplicate(&data, "p2").unwrap();
    assert_is_copy(&data, "p3");
    assert!(names_in(&elsewhere).is_empty());
}

/// At each step, a copy of the data folder stands for what a kill there leaves.
#[test]
fn a_kill_at_any_step_lists_no_profile_and_the_next_one_starts_clean() {
    let data = setup("killed");
    let mut left = Vec::new();
    duplicate_with(&data, "p2", &mut |step| {
        let copy = scratch(&format!("killed-{}", left.len()));
        let copied = Command::new("/bin/cp")
            .arg("-Rp")
            .arg(data.join("."))
            .arg(&copy)
            .status()
            .unwrap();
        assert!(copied.success());
        left.push((step, copy));
    })
    .unwrap();
    // One step per file, the options among them, then the last two.
    assert_eq!(left.len(), CONTENT.len() + 3);

    for (n, (step, data)) in left.into_iter().enumerate() {
        assert_eq!(listed(&data), ["p1", "p2"], "{step:?}");
        let folders = names_in(&data.join(PROFILE_DATA_DIR));
        assert!(folders.len() > 1, "{step:?}: {folders:?}");
        if n % 2 == 0 {
            create(&data, "New", None).unwrap();
            assert!(worlds(&data, "p3").is_empty());
        }
        let new = duplicate(&data, "p2").unwrap();
        assert_is_copy(&data, new.id());
        let folders = names_in(&data.join(PROFILE_DATA_DIR));
        assert!(
            !folders.iter().any(|name| name.starts_with('.')),
            "{step:?}: {folders:?}"
        );
    }
}

#[test]
fn it_is_refused_while_a_game_runs() {
    for id in ["p2", "p1"] {
        let data = setup(&format!("playing-{id}"));
        let game = FakeGame::start(&data, id);
        let error = refused(&data, &mut |_| panic!("the copy began"));
        assert!(
            matches!(&error, DuplicateError::Claim(LaunchError::Playing { profile }) if profile == id),
            "{error:?}"
        );
        drop(game);
        duplicate(&data, "p2").unwrap();
    }
}

#[test]
fn no_game_can_start_until_the_copy_is_the_new_profiles() {
    let data = setup("claimed");
    let (sender, claimed) = mpsc::channel();
    let mut asked = false;
    duplicate_with(&data, "p2", &mut |step| {
        if !asked {
            asked = true;
            let (data, sender) = (data.clone(), sender.clone());
            thread::spawn(move || {
                let claim = launch::claim(&data);
                sender.send(claim.map(|_| listed(&data))).unwrap();
            });
        }
        let waited = claimed.recv_timeout(Duration::from_millis(100));
        assert!(
            matches!(waited, Err(RecvTimeoutError::Timeout)),
            "a game could start at {step:?}"
        );
        // The app's look at whether a game runs does not wait for the copy.
        assert!(launch::running(&data).unwrap().is_none());
    })
    .unwrap();
    let after = claimed.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(after.unwrap(), ["p1", "p2", "p3"]);
}

#[test]
fn profiles_can_change_while_the_copy_is_made() {
    let data = setup("meanwhile");
    let copy = duplicate_with(&data, "p2", &mut |step| {
        if step == Step::AllCopied {
            assert_eq!(create(&data, "New", None).unwrap().id(), "p3");
            set_version(&data, "p2", "1.26.80.1").unwrap();
        }
    })
    .unwrap();
    assert_eq!((copy.id(), copy.version()), ("p4", Some("1.26.80.1")));
    assert!(worlds(&data, "p3").is_empty());
    assert_is_copy(&data, "p4");

    let mut gone = Vec::new();
    let error = duplicate_with(&data, "p2", &mut |step| {
        if step == Step::AllCopied {
            delete(&data, "p2").unwrap();
            gone = fs::read(data.join(PROFILES_FILE)).unwrap();
        }
    })
    .unwrap_err();
    assert!(
        matches!(&error, DuplicateError::Profiles(ProfileError::UnknownId { id }) if id == "p2"),
        "{error:?}"
    );
    assert_eq!(fs::read(data.join(PROFILES_FILE)).unwrap(), gone);
    assert_eq!(names_in(&data.join(PROFILE_DATA_DIR)), ["p2", "p4"]);
}

#[test]
fn threads_that_add_profiles_at_once_never_share_an_id_or_a_folder() {
    let data = setup("threads");
    write(
        &profile_data_dir(&data, "p1").join("games/com.mojang/minecraftWorlds/other/level.dat"),
        "other",
    );
    let added: Vec<(String, &[&str])> = thread::scope(|scope| {
        let threads: Vec<_> = (0..24)
            .map(|n| {
                let data = &data;
                scope.spawn(move || match n % 3 {
                    0 => (duplicate(data, "p1").unwrap(), &["other"][..]),
                    1 => (duplicate(data, "p2").unwrap(), &["w1", "w2"][..]),
                    _ => (create(data, "New", None).unwrap(), &[][..]),
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .map(|(profile, worlds)| (profile.id().to_owned(), worlds))
            .collect()
    });
    let ids: HashSet<&String> = added.iter().map(|(id, _)| id).collect();
    assert_eq!(ids.len(), added.len());
    let listed = listed(&data);
    assert_eq!(listed.len(), added.len() + 2);
    for (id, expected) in &added {
        assert!(listed.contains(id), "{id} is not in the list");
        let mut worlds = worlds(&data, id);
        worlds.sort();
        assert_eq!(worlds, *expected, "{id}");
    }
}

#[test]
fn a_first_list_never_loses_a_profile_made_at_the_same_time() {
    for n in 0..50 {
        let data = scratch(&format!("first-{n}"));
        thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| list(&data).unwrap());
            }
            scope.spawn(|| create(&data, "New", None).unwrap());
        });
        assert_eq!(listed(&data), ["p1", "p2"]);
    }
}
