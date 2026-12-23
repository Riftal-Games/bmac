use std::collections::HashSet;
use std::os::unix::fs::symlink;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use super::*;
use crate::content::archive::ArchiveError;
use crate::content::fixture::{FakeGame, LEVEL_DAT, pack_zip, world_zip, zip};
use crate::content::tests::{PROFILE, data_with_profiles, worlds_dir};
use crate::content::worlds;
use crate::{paths, profiles};

/// A data folder with the profiles `p1` and `p2`, and files to import into `p2`.
pub(super) struct Setup {
    pub(super) data: PathBuf,
}

impl Setup {
    pub(super) fn new(test: &str) -> Self {
        Self {
            data: data_with_profiles(&format!("import-{test}")),
        }
    }

    pub(super) fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let file = self.data.join(name);
        fs::write(&file, bytes).unwrap();
        file
    }

    fn import(&self, bytes: &[u8]) -> Result<Imported, ContentError> {
        import(&self.data, PROFILE, &self.file("picked.mcworld", bytes))
    }

    /// The one world an import of `bytes` adds.
    fn world(&self, bytes: &[u8]) -> Added {
        let imported = self.import(bytes).unwrap();
        let [added] = imported.added() else {
            panic!("{imported:?}");
        };
        assert_eq!(added.kind(), ItemKind::World);
        added.clone()
    }

    pub(super) fn profile_folder(&self) -> PathBuf {
        paths::profile_data_dir(&self.data, PROFILE)
    }

    /// Checks that no world was added and no temp folder is left.
    fn assert_nothing_added(&self) {
        assert_eq!(names(&worlds_dir(&self.data)), [""; 0]);
        self.assert_no_temp_folder();
    }

    pub(super) fn assert_no_temp_folder(&self) {
        let mut left = names(&self.profile_folder());
        left.retain(|name| name != "games");
        assert_eq!(left, [""; 0]);
    }
}

/// The sorted names in `folder`, none when it does not exist.
pub(super) fn names(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn assert_new_id(id: &str) {
    assert_eq!(id.len(), 12, "{id:?}");
    assert!(id.bytes().all(|b| b.is_ascii_alphanumeric()), "{id:?}");
}

#[test]
fn a_world_at_the_root_becomes_a_new_world_folder() {
    let s = Setup::new("root");
    assert!(!s.profile_folder().exists());
    let added = s.world(&world_zip("", "§aMy World\n"));
    assert_new_id(added.id());
    assert_eq!(added.name(), "My World");

    let folder = worlds_dir(&s.data).join(added.id());
    assert_eq!(names(&folder), ["db", "level.dat", "levelname.txt"]);
    assert_eq!(fs::read(folder.join("level.dat")).unwrap(), LEVEL_DAT);
    assert_eq!(names(&folder.join("db")), ["CURRENT"]);
    let listed = worlds(&s.data, PROFILE).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].id(), listed[0].name()),
        (added.id(), added.name())
    );
    s.assert_no_temp_folder();
}

#[test]
fn a_world_inside_one_top_folder_is_added_without_that_folder() {
    let s = Setup::new("top-folder");
    let added = s.world(&zip(&[
        ("Some Folder/level.dat", LEVEL_DAT),
        ("Some Folder/levelname.txt", b"Inner"),
        ("Some Folder/behavior_packs/bp/manifest.json", b"{}"),
        ("read me.txt", b"left out"),
        ("__MACOSX/Some Folder/._level.dat", b"left out"),
    ]));
    assert_new_id(added.id());
    assert_eq!(added.name(), "Inner");
    let folder = worlds_dir(&s.data).join(added.id());
    assert_eq!(
        names(&folder),
        ["behavior_packs", "level.dat", "levelname.txt"]
    );
    assert_eq!(names(&worlds_dir(&s.data)), [added.id()]);
    s.assert_no_temp_folder();
}

#[test]
fn a_world_without_a_name_goes_by_its_new_id() {
    let s = Setup::new("unnamed");
    let added = s.world(&zip(&[("level.dat", LEVEL_DAT)]));
    assert_eq!(added.name(), added.id());
}

#[test]
fn the_extension_may_be_in_any_case() {
    let s = Setup::new("extension-case");
    let file = s.file("World.McWorld", &world_zip("", "A"));
    import(&s.data, PROFILE, &file).unwrap();
    assert_eq!(names(&worlds_dir(&s.data)).len(), 1);
    assert!(file.exists());
}

#[test]
fn importing_a_file_twice_gives_two_worlds() {
    let s = Setup::new("twice");
    let bytes = world_zip("", "Twin");
    let first = s.world(&bytes);
    let second = s.world(&bytes);
    assert_ne!(first.id(), second.id());
    let mut ids = [first.id(), second.id()];
    ids.sort();
    assert_eq!(names(&worlds_dir(&s.data)), ids);
}

#[test]
fn new_ids_are_12_letters_and_digits_and_differ() {
    let ids: HashSet<String> = (0..200).map(|_| new_id().unwrap()).collect();
    assert_eq!(ids.len(), 200);
    for id in &ids {
        assert_new_id(id);
    }
}

#[test]
fn an_id_something_already_has_is_passed_over() {
    let s = Setup::new("taken-id");
    let parent = s.data.join("parent");
    // An empty folder, which a plain rename would replace.
    fs::create_dir_all(parent.join("empty")).unwrap();
    fs::write(parent.join("file"), b"kept").unwrap();
    symlink(s.data.join("nowhere"), parent.join("link")).unwrap();
    let folder = s.data.join("new");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("level.dat"), LEVEL_DAT).unwrap();

    let mut ids = ["empty", "file", "link", "free", "unused"].into_iter();
    let id = move_to_new_id(
        &folder,
        &parent,
        || Ok(ids.next().unwrap().to_owned()),
        &mut Moves::new(&mut |_| {}),
    )
    .unwrap();
    assert_eq!(id, "free");
    assert_eq!(names(&parent), ["empty", "file", "free", "link"]);
    assert_eq!(names(&parent.join("empty")), [""; 0]);
    assert_eq!(fs::read(parent.join("file")).unwrap(), b"kept");
    assert_eq!(names(&parent.join("free")), ["level.dat"]);
}

#[test]
fn a_zip_without_a_world_is_not_content() {
    let pack = pack_zip("", "Pack", "u", "resources");
    let cases: [(&str, Vec<u8>); 6] = [
        ("empty", zip(&[])),
        ("pack", pack),
        ("two-deep", world_zip("a/b/", "Deep")),
        (
            "two-folders",
            zip(&[("a/level.dat", LEVEL_DAT), ("b/file", b"")]),
        ),
        ("level-dat-is-a-folder", zip(&[("level.dat/file", b"")])),
        ("no-level-dat", zip(&[("levelname.txt", b"Name")])),
    ];
    for (case, bytes) in cases {
        let s = Setup::new(&format!("no-world-{case}"));
        let error = s.import(&bytes).unwrap_err();
        assert!(
            matches!(error, ContentError::NotContent),
            "{case}: {error:?}"
        );
        s.assert_nothing_added();
    }
}

#[test]
fn a_file_that_is_not_a_zip_is_not_content() {
    let s = Setup::new("not-a-zip");
    for bytes in [&b""[..], b"not a zip", &world_zip("", "Cut")[..80]] {
        let error = s.import(bytes).unwrap_err();
        assert!(matches!(error, ContentError::NotContent), "{error:?}");
    }
    let folder = s.data.join("folder.mcworld");
    fs::create_dir(&folder).unwrap();
    let error = import(&s.data, PROFILE, &folder).unwrap_err();
    assert!(matches!(error, ContentError::NotContent), "{error:?}");
    s.assert_nothing_added();
}

#[test]
fn another_extension_is_not_content() {
    let s = Setup::new("other-extension");
    for name in ["a.zip", "mcaddon", "mcworld", ".mcworld", "a.mcworld.txt"] {
        let file = s.file(name, &world_zip("", "A"));
        let error = import(&s.data, PROFILE, &file).unwrap_err();
        assert!(
            matches!(error, ContentError::NotContent),
            "{name}: {error:?}"
        );
    }
    s.assert_nothing_added();
}

#[test]
fn an_archive_bmac_refuses_keeps_its_reason_and_adds_nothing() {
    let s = Setup::new("refused-archive");
    let error = s
        .import(&zip(&[("level.dat", LEVEL_DAT), ("../out", b"x")]))
        .unwrap_err();
    assert!(
        matches!(&error, ContentError::Archive(error) if matches!(**error, ArchiveError::Entry { entry: 1, .. })),
        "{error:?}"
    );
    s.assert_nothing_added();
}

#[test]
fn a_missing_file_is_an_error_without_its_path() {
    let s = Setup::new("missing-file");
    let error = import(&s.data, PROFILE, &s.data.join("gone.mcworld")).unwrap_err();
    let shown = format!("{error} {error:?}");
    assert!(matches!(error, ContentError::Archive(_)), "{shown}");
    assert!(!shown.contains("gone"), "{shown}");
}

#[test]
fn an_unknown_profile_gets_no_folder() {
    let s = Setup::new("unknown-profile");
    let file = s.file("a.mcworld", &world_zip("", "A"));
    let error = import(&s.data, "p9", &file).unwrap_err();
    assert!(
        matches!(&error, ContentError::UnknownProfile { id } if id == "p9"),
        "{error:?}"
    );
    assert!(!s.data.join(paths::PROFILE_DATA_DIR).exists());
}

#[test]
fn a_linked_folder_on_the_way_is_refused_and_nothing_is_written_through_it() {
    for (link, label) in [
        ("games", "games"),
        ("games/com.mojang", "com.mojang"),
        ("games/com.mojang/minecraftWorlds", "minecraftWorlds"),
    ] {
        let s = Setup::new(&format!("linked-{label}"));
        let target = s.data.join("target");
        fs::create_dir(&target).unwrap();
        let link = s.profile_folder().join(link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&target, &link).unwrap();
        let error = s.import(&world_zip("", "A")).unwrap_err();
        assert!(
            matches!(error, ContentError::LinkedFolder { folder } if folder == label),
            "{label}: {error:?}"
        );
        assert_eq!(names(&target), [""; 0], "{label}");
        s.assert_no_temp_folder();
    }
}

#[test]
fn a_running_game_is_noticed_before_the_file_is_read() {
    let s = Setup::new("playing");
    let _game = FakeGame::start(&s.data, PROFILE);
    // Reading this file would give `NotContent`.
    let error = s.import(b"not a zip").unwrap_err();
    assert!(matches!(error, ContentError::Playing), "{error:?}");
    assert!(!s.profile_folder().exists());
}

#[test]
fn a_game_that_starts_while_the_file_is_unpacked_stops_the_import() {
    let s = Setup::new("playing-late");
    let file = s.file("a.mcworld", &world_zip("", "A"));
    let mut game = None;
    let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if step == Step::Unpacked {
            game = Some(FakeGame::start(&s.data, PROFILE));
        }
    })
    .unwrap_err();
    assert!(game.is_some());
    assert!(matches!(error, ContentError::Playing), "{error:?}");
    s.assert_nothing_added();

    drop(game);
    import(&s.data, PROFILE, &file).unwrap();
    assert_eq!(names(&worlds_dir(&s.data)).len(), 1);
}

#[test]
fn another_profiles_game_does_not_block_an_import() {
    let s = Setup::new("playing-other");
    let _game = FakeGame::start(&s.data, "p1");
    s.world(&world_zip("", "A"));
}

#[test]
fn a_record_that_cannot_be_read_refuses_the_import_without_a_path() {
    let s = Setup::new("bad-record");
    let record = s.data.join(RUNNING_FILE);
    fs::write(&record, b"not json").unwrap();
    let unreadable = s.import(&world_zip("", "A")).unwrap_err();
    fs::remove_file(&record).unwrap();
    symlink(s.data.join("elsewhere"), &record).unwrap();
    let linked = s.import(&world_zip("", "A")).unwrap_err();
    for error in [unreadable, linked] {
        let shown = format!("{error} {error:?}");
        assert!(matches!(error, ContentError::GameCheck(_)), "{shown}");
        assert!(!shown.contains(&*s.data.to_string_lossy()), "{shown}");
    }
    s.assert_nothing_added();
}

fn addon_with_two_worlds() -> Vec<u8> {
    zip(&[
        ("a.mcworld", &world_zip("", "A")),
        ("b.mcworld", &world_zip("", "B")),
    ])
}

/// Everything in the data folder that is the profile's: its folder with all it holds, and what a delete took out.
fn left_of_the_profile(s: &Setup) -> Vec<String> {
    let mut left: Vec<String> = names(&s.data)
        .into_iter()
        .filter(|name| name.starts_with(".deleted-profile-"))
        .collect();
    let mut waiting = vec![s.profile_folder()];
    while let Some(folder) = waiting.pop() {
        if folder.exists() {
            left.push(folder.display().to_string());
            waiting.extend(names(&folder).iter().map(|name| folder.join(name)));
        }
    }
    left
}

/// Each delete runs on the import's own thread, so it also shows that the import holds no lock at these steps.
#[test]
fn an_import_whose_profile_is_deleted_meanwhile_is_refused_and_leaves_no_folder() {
    type Delete = fn(&Path);
    let deletes: [(&str, Delete); 2] = [
        ("with-data", |data| {
            profiles::delete_with_data(data, PROFILE).unwrap()
        }),
        ("plain", |data| profiles::delete(data, PROFILE).unwrap()),
    ];
    for (how, delete) in deletes {
        for (n, at) in [
            Step::Unpacking(archive::Step::Checked),
            Step::Unpacking(archive::Step::Made),
            Step::Unpacked,
        ]
        .into_iter()
        .enumerate()
        {
            for (name, bytes) in [
                ("a.mcworld", world_zip("", "A")),
                ("a.mcaddon", addon_with_two_worlds()),
            ] {
                let case = format!("{how} {at:?} {name}");
                let s = Setup::new(&format!("deleted-{how}-{n}-{name}"));
                let file = s.file(name, &bytes);
                let mut made = 0;
                let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
                    made += usize::from(step == Step::Unpacking(archive::Step::Made));
                    if step == at {
                        delete(&s.data);
                    }
                })
                .unwrap_err();
                assert!(
                    matches!(&error, ContentError::UnknownProfile { id } if id == PROFILE),
                    "{case}: {error:?}"
                );
                // Not even for a moment: a kill would leave it.
                let deleted_first = at == Step::Unpacking(archive::Step::Checked);
                assert_eq!(made, usize::from(!deleted_first), "{case}: folders made");
                assert_eq!(left_of_the_profile(&s), [""; 0], "{case}");
            }
        }
    }
}

#[test]
fn an_import_refused_after_a_plain_delete_leaves_the_worlds_that_delete_kept() {
    let s = Setup::new("deleted-keeps-worlds");
    let kept = s.world(&world_zip("", "Kept"));
    let file = s.file("b.mcworld", &world_zip("", "B"));
    let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if step == Step::Unpacked {
            profiles::delete(&s.data, PROFILE).unwrap();
        }
    })
    .unwrap_err();
    assert!(
        matches!(error, ContentError::UnknownProfile { .. }),
        "{error:?}"
    );
    assert_eq!(names(&worlds_dir(&s.data)), [kept.id()]);
    s.assert_no_temp_folder();
}

/// A delete that came between the look for the profile and the making of its folder would leave that folder behind.
#[test]
fn a_delete_that_comes_once_the_profile_is_found_waits_until_its_folder_is_made() {
    let s = Setup::new("delete-waits-for-folder");
    let file = s.file("a.mcworld", &world_zip("", "A"));
    let (sender, deleted) = mpsc::channel();
    let mut found = false;
    let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if step == Step::Unpacking(archive::Step::Found) {
            found = true;
            let (data, sender) = (s.data.clone(), sender.clone());
            thread::spawn(move || sender.send(profiles::delete_with_data(&data, PROFILE)));
            let early = deleted.recv_timeout(Duration::from_millis(200));
            assert!(early.is_err(), "the delete did not wait: {early:?}");
        } else if step == Step::Unpacking(archive::Step::Made) {
            let done = deleted.recv_timeout(Duration::from_secs(20));
            done.expect("the import still holds the lock").unwrap();
        }
    })
    .unwrap_err();
    assert!(found);
    assert!(
        matches!(error, ContentError::UnknownProfile { .. }),
        "{error:?}"
    );
    assert_eq!(left_of_the_profile(&s), [""; 0]);
}

/// A look before the import has the lock would still find the profile.
#[test]
fn an_import_that_waits_for_the_lock_looks_for_the_profile_after_the_wait() {
    let s = Setup::new("looks-after-wait");
    let file = s.file("a.mcworld", &world_zip("", "A"));
    let mut reached = Vec::new();
    let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        reached.push(step);
        if step == Step::Unpacking(archive::Step::Checked) {
            let lock = profiles::Lock::take(&s.data).unwrap();
            let data = s.data.clone();
            // What a delete does while it holds the lock.
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(200));
                let list = data.join(profiles::PROFILES_FILE);
                let mut store: serde_json::Value =
                    serde_json::from_slice(&fs::read(&list).unwrap()).unwrap();
                let listed = store["profiles"].as_array_mut().unwrap();
                listed.retain(|profile| profile["id"] != PROFILE);
                fs::write(&list, store.to_string()).unwrap();
                drop(lock);
            });
        }
    })
    .unwrap_err();
    assert!(
        matches!(error, ContentError::UnknownProfile { .. }),
        "{error:?}"
    );
    assert_eq!(reached, [Step::Unpacking(archive::Step::Checked)]);
    assert_eq!(left_of_the_profile(&s), [""; 0]);
}

#[test]
fn a_delete_that_comes_while_the_items_are_moved_waits_for_all_of_them() {
    let s = Setup::new("delete-waits");
    let file = s.file("a.mcaddon", &addon_with_two_worlds());
    let (sender, deleted) = mpsc::channel();
    let mut moves = 0;
    let imported = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if step != Step::Moved {
            return;
        }
        moves += 1;
        if moves == 1 {
            let (data, sender) = (s.data.clone(), sender.clone());
            thread::spawn(move || sender.send(profiles::delete_with_data(&data, PROFILE)));
            let early = deleted.recv_timeout(Duration::from_millis(200));
            assert!(early.is_err(), "the delete did not wait: {early:?}");
        }
    })
    .unwrap();
    assert_eq!((moves, imported.added().len()), (2, 2));
    deleted
        .recv_timeout(Duration::from_secs(20))
        .unwrap()
        .unwrap();
    assert_eq!(left_of_the_profile(&s), [""; 0]);
}

/// A duplicate holds the claim for as long as it copies, and a launch while it prepares.
#[test]
fn an_import_does_not_wait_for_the_claim_even_with_a_stale_record() {
    let s = Setup::new("claim-held");
    let file = s.file("a.mcworld", &world_zip("", "A"));
    let _claim = launch::claim(&s.data).unwrap();
    let (sender, imported) = mpsc::channel();
    let data = s.data.clone();
    thread::spawn(move || {
        let result = import_with(&data, PROFILE, &file, &Limits::default(), &mut |step| {
            if step == Step::Unpacked {
                // No process has this start time, so the game it names is gone.
                let record = r#"{"schema":1,"pid":99999,"started":"never","profile":"p2","log":"/nowhere.log",
                    "owner":99999,"owner_started":"never"}"#;
                fs::write(data.join(RUNNING_FILE), record).unwrap();
            }
        });
        sender.send(result).unwrap();
    });
    let result = imported.recv_timeout(Duration::from_secs(20));
    result.expect("the import waits for the claim").unwrap();
}
