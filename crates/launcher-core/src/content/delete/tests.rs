use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use super::*;
use crate::content::fixture::{FakeGame, LEVEL_DAT, pack_zip, world_zip};
use crate::content::import;
use crate::content::tests::{PROFILE, data_with_profiles};

const KINDS: [ItemKind; 3] = [
    ItemKind::World,
    ItemKind::ResourcePack,
    ItemKind::BehaviorPack,
];

/// A data folder with the profiles `p1` and `p2`, each with the items `one` and `two` of every kind.
struct Setup {
    data: PathBuf,
}

impl Setup {
    fn new(test: &str) -> Self {
        let s = Self {
            data: data_with_profiles(&format!("delete-{test}")),
        };
        for profile in ["p1", PROFILE] {
            for kind in KINDS {
                for id in ["one", "two"] {
                    fill(&s.items(profile, kind).join(id));
                }
            }
        }
        s
    }

    fn profile_folder(&self) -> PathBuf {
        paths::profile_data_dir(&self.data, PROFILE)
    }

    fn items(&self, profile: &str, kind: ItemKind) -> PathBuf {
        paths::profile_data_dir(&self.data, profile)
            .join("games/com.mojang")
            .join(kind.folder())
    }

    fn worlds(&self) -> PathBuf {
        self.items(PROFILE, ItemKind::World)
    }

    fn delete(&self, kind: ItemKind, id: &str) -> Result<(), ContentError> {
        delete(&self.data, PROFILE, kind, id)
    }

    /// Deletes the world `one`, calling `at` when `step` is reached.
    fn world_with(&self, step: Step, at: impl FnOnce()) -> Result<(), ContentError> {
        let mut at = Some(at);
        let result = delete_with(
            &self.data,
            PROFILE,
            ItemKind::World,
            "one",
            &mut |reached| {
                if reached == step {
                    at.take().unwrap()();
                }
            },
        );
        assert!(at.is_none(), "{step:?} was not reached: {result:?}");
        result
    }

    /// What the profile's folder holds beside `games`.
    fn beside_games(&self) -> Vec<String> {
        let mut left = names(&self.profile_folder());
        left.retain(|name| name != "games");
        left
    }

    /// Runs the clean-up of an import or delete until nothing is left beside `games`.
    fn clean_up(&self) {
        until(|| {
            archive::remove_leftovers(&self.profile_folder());
            self.beside_games().is_empty()
        });
    }

    /// Checks that both profiles hold every item whole, but `gone` of `p2`, and that no temp folder is left.
    fn assert_all_but(&self, gone: &[(ItemKind, &str)]) {
        for profile in ["p1", PROFILE] {
            for kind in KINDS {
                let mut wanted = vec!["one", "two"];
                if profile == PROFILE {
                    wanted.retain(|id| !gone.contains(&(kind, id)));
                }
                let folder = self.items(profile, kind);
                assert_eq!(names(&folder), wanted, "{profile} {kind:?}");
                for id in wanted {
                    assert_whole(&folder.join(id));
                }
            }
        }
        assert_eq!(self.beside_games(), [""; 0]);
    }
}

/// Waits for `done`. A process that another test starts shares this one's open locks until its exec, so a lock can
/// outlast its holder for a moment.
fn until(mut done: impl FnMut() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("not done after 5 seconds");
}

/// Makes an item's folder at `folder`: a file at its root and one in a folder.
fn fill(folder: &Path) {
    fs::create_dir_all(folder.join("db")).unwrap();
    fs::write(folder.join("level.dat"), LEVEL_DAT).unwrap();
    fs::write(folder.join("db/CURRENT"), b"MANIFEST-000001\n").unwrap();
}

fn assert_whole(folder: &Path) {
    assert_eq!(names(folder), ["db", "level.dat"], "{folder:?}");
    assert_eq!(names(&folder.join("db")), ["CURRENT"], "{folder:?}");
}

/// The sorted names in `folder`.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn assert_unknown(result: Result<(), ContentError>, kind: ItemKind, id: &str) {
    assert!(
        matches!(&result, Err(ContentError::UnknownItem { kind: k, id: i }) if *k == kind && i == id),
        "{kind:?} {id:?}: {result:?}"
    );
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_delete_removes_the_one_item_named() {
    for kind in KINDS {
        let s = Setup::new(&format!("one-{}", kind.as_str()));
        s.delete(kind, "one").unwrap();
        s.assert_all_but(&[(kind, "one")]);
        assert_unknown(s.delete(kind, "one"), kind, "one");
        s.delete(kind, "two").unwrap();
        s.assert_all_but(&[(kind, "one"), (kind, "two")]);
    }
}

#[test]
fn an_id_the_listing_does_not_show_is_unknown_and_deletes_nothing() {
    let s = Setup::new("ids");
    fs::write(s.worlds().join("file"), b"kept").unwrap();
    fill(&s.worlds().join(".hidden"));
    fill(&s.worlds().join("line\nbreak"));
    fill(&s.items(PROFILE, ItemKind::ResourcePack).join("only-rp"));
    let absolute = s.worlds().join("one").into_os_string().into_string();
    for id in [
        "",
        ".",
        "..",
        "/",
        "./one",
        "one/",
        "one/.",
        "one/db",
        "one/..",
        "../minecraftWorlds/one",
        "../resource_packs/one",
        "../../../../p1/games/com.mojang/minecraftWorlds/one",
        absolute.unwrap().as_str(),
        "one\0",
        "one\n",
        " one",
        "one ",
        "three",
        "only-rp",
        "file",
        ".hidden",
        "line\nbreak",
        // The usual macOS volume finds the folder `one` by each of these.
        "ONE",
        "One",
    ] {
        assert_unknown(s.delete(ItemKind::World, id), ItemKind::World, id);
    }
    assert_eq!(
        names(&s.worlds()),
        [".hidden", "file", "line\nbreak", "one", "two"]
    );
    assert_whole(&s.worlds().join("one"));
    assert_whole(&s.worlds().join(".hidden"));
    assert_eq!(s.beside_games(), [""; 0]);
}

#[test]
fn an_unknown_profile_or_one_that_never_ran_deletes_nothing() {
    let s = Setup::new("profiles");
    for id in ["p9", "P2", "", "../p2", "p1/../p2"] {
        let error = delete(&s.data, id, ItemKind::World, "one").unwrap_err();
        assert!(
            matches!(error, ContentError::UnknownProfile { .. }),
            "{id:?}: {error:?}"
        );
    }
    s.assert_all_but(&[]);

    fs::remove_dir_all(s.profile_folder()).unwrap();
    assert_unknown(s.delete(ItemKind::World, "one"), ItemKind::World, "one");
    assert!(!s.profile_folder().exists());
}

#[test]
fn a_linked_item_is_unknown_and_it_and_its_target_stay() {
    let s = Setup::new("linked-item");
    let target = s.data.join("target");
    fill(&target);
    for (name, target) in [
        ("away", target.as_path()),
        ("beside", Path::new("two")),
        ("broken", Path::new("nowhere")),
    ] {
        let link = s.worlds().join(name);
        symlink(target, &link).unwrap();
        assert_unknown(s.delete(ItemKind::World, name), ItemKind::World, name);
        assert_eq!(fs::read_link(&link).unwrap(), target);
        fs::remove_file(link).unwrap();
    }
    assert_whole(&target);
    s.assert_all_but(&[]);
}

#[test]
fn links_in_an_item_are_removed_and_not_followed() {
    let s = Setup::new("links-inside");
    let target = s.data.join("target");
    fill(&target);
    symlink(&target, s.worlds().join("one/folder")).unwrap();
    symlink(target.join("level.dat"), s.worlds().join("one/file")).unwrap();
    symlink(s.worlds().join("two"), s.worlds().join("one/db/two")).unwrap();
    s.delete(ItemKind::World, "one").unwrap();
    assert_whole(&target);
    s.assert_all_but(&[(ItemKind::World, "one")]);
}

/// Each folder on the way to a world, relative to the data folder, with the name an error gives it.
const ON_THE_WAY: [(&str, &str); 5] = [
    ("profile-data", "profile-data"),
    ("profile-data/p2", "profile"),
    ("profile-data/p2/games", "games"),
    ("profile-data/p2/games/com.mojang", "com.mojang"),
    (
        "profile-data/p2/games/com.mojang/minecraftWorlds",
        "minecraftWorlds",
    ),
];

/// Moves the folder `at` in the data folder to `moved` and puts a link to it there.
fn swap_for_link(s: &Setup, at: &str) -> PathBuf {
    let moved = s.data.join("moved");
    fs::rename(s.data.join(at), &moved).unwrap();
    symlink(&moved, s.data.join(at)).unwrap();
    moved
}

#[test]
fn a_linked_folder_on_the_way_is_refused_whether_it_is_there_before_the_check_or_after() {
    for late in [false, true] {
        for (at, label) in ON_THE_WAY {
            let s = Setup::new(&format!("linked-{label}-{late}"));
            let result = if late {
                s.world_with(Step::Checked, || {
                    swap_for_link(&s, at);
                })
            } else {
                swap_for_link(&s, at);
                s.delete(ItemKind::World, "one")
            };
            assert!(
                matches!(result, Err(ContentError::LinkedFolder { folder }) if folder == label),
                "{at} {late}: {result:?}"
            );
            fs::remove_file(s.data.join(at)).unwrap();
            fs::rename(s.data.join("moved"), s.data.join(at)).unwrap();
            // One made before the swap can be out of reach of its removal, which goes by path.
            assert!(late || s.beside_games().is_empty());
            s.clean_up();
            s.assert_all_but(&[]);
        }
    }
}

#[test]
fn a_data_folder_swapped_for_a_link_after_the_check_is_refused() {
    let s = Setup::new("linked-data");
    let moved = s.data.with_file_name("delete-linked-data-moved");
    let _ = fs::remove_dir_all(&moved);
    let result = s.world_with(Step::Checked, || {
        fs::rename(&s.data, &moved).unwrap();
        symlink(&moved, &s.data).unwrap();
    });
    assert!(matches!(result, Err(ContentError::Read(_))), "{result:?}");
    fs::remove_file(&s.data).unwrap();
    fs::rename(&moved, &s.data).unwrap();
    s.assert_all_but(&[]);
}

#[test]
fn a_link_to_another_profile_put_on_the_way_late_leads_the_delete_nowhere() {
    for (at, _) in ON_THE_WAY.into_iter().skip(1) {
        let s = Setup::new(&format!("late-{}", at.matches('/').count()));
        let others = s.data.join(at.replacen("p2", "p1", 1));
        let moved = s.data.join("moved");
        s.world_with(Step::Opened, || {
            fs::rename(s.data.join(at), &moved).unwrap();
            symlink(&others, s.data.join(at)).unwrap();
        })
        .unwrap();
        fs::remove_file(s.data.join(at)).unwrap();
        fs::rename(&moved, s.data.join(at)).unwrap();
        s.clean_up();
        s.assert_all_but(&[(ItemKind::World, "one")]);
    }
}

#[test]
fn what_takes_the_items_place_after_the_check_is_put_back() {
    let s = Setup::new("swapped-item");
    let aside = s.data.join("aside");
    let one = s.worlds().join("one");
    let restore = || {
        if fs::symlink_metadata(&one).unwrap().is_symlink() {
            fs::remove_file(&one).unwrap();
        } else {
            fs::remove_dir_all(&one).unwrap();
        }
        fs::rename(&aside, &one).unwrap();
        s.assert_all_but(&[]);
    };

    let result = s.world_with(Step::Opened, || {
        fs::rename(&one, &aside).unwrap();
        symlink("two", &one).unwrap();
    });
    assert_unknown(result, ItemKind::World, "one");
    assert_eq!(fs::read_link(&one).unwrap(), Path::new("two"));
    restore();

    let result = s.world_with(Step::Opened, || {
        fs::rename(&one, &aside).unwrap();
        fill(&one);
    });
    assert_unknown(result, ItemKind::World, "one");
    assert_whole(&one);
    restore();

    let result = s.world_with(Step::Opened, || fs::rename(&one, &aside).unwrap());
    assert_unknown(result, ItemKind::World, "one");
    assert_eq!(names(&s.worlds()), ["two"]);
    fs::create_dir(&one).unwrap();
    restore();
}

#[test]
fn what_is_put_back_replaces_nothing() {
    let s = Setup::new("put-back-taken");
    let one = s.worlds().join("one");
    fs::write(s.worlds().join("one-2"), b"kept").unwrap();
    let result = delete_with(
        &s.data,
        PROFILE,
        ItemKind::World,
        "one",
        &mut |step| match step {
            Step::Checked => {}
            Step::Opened => {
                fs::rename(&one, s.data.join("aside")).unwrap();
                symlink("two", &one).unwrap();
            }
            Step::Moved => fs::create_dir(&one).unwrap(),
        },
    );
    assert_unknown(result, ItemKind::World, "one");
    assert_eq!(names(&s.worlds()), ["one", "one-2", "one-3", "two"]);
    assert_eq!(names(&one), [""; 0]);
    assert_eq!(fs::read(s.worlds().join("one-2")).unwrap(), b"kept");
    assert_eq!(
        fs::read_link(s.worlds().join("one-3")).unwrap(),
        Path::new("two")
    );
    assert_eq!(s.beside_games(), [""; 0]);
}

#[test]
fn what_cannot_be_put_back_is_kept_out_of_reach_of_the_clean_up() {
    let s = Setup::new("put-back-fails");
    let one = s.worlds().join("one");
    let result = delete_with(
        &s.data,
        PROFILE,
        ItemKind::World,
        "one",
        &mut |step| match step {
            Step::Checked => {}
            Step::Opened => {
                fs::rename(&one, s.data.join("aside")).unwrap();
                fill(&one);
            }
            Step::Moved => set_mode(&s.worlds(), 0o555),
        },
    );
    set_mode(&s.worlds(), 0o755);
    assert!(matches!(result, Err(ContentError::Write(_))), "{result:?}");
    s.delete(ItemKind::World, "two").unwrap();
    let left = s.beside_games();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].starts_with("kept.delete-"), "{left:?}");
    assert_whole(&s.profile_folder().join(&left[0]).join(ITEM));
}

#[test]
fn a_kill_at_any_point_leaves_the_item_whole_in_the_games_folder_or_gone_from_it() {
    let s = Setup::new("kill");
    let mut seen = Vec::new();
    delete_with(&s.data, PROFILE, ItemKind::World, "one", &mut |step| {
        let temp = s.beside_games();
        assert_eq!(temp.len(), 1, "{temp:?}");
        assert!(temp[0].starts_with(".delete-"), "{temp:?}");
        let out = s.profile_folder().join(&temp[0]).join(ITEM);
        if step == Step::Moved {
            assert_eq!(names(&s.worlds()), ["two"]);
            assert_whole(&out);
        } else {
            assert_whole(&s.worlds().join("one"));
            assert!(!out.exists());
        }
        seen.push(step);
    })
    .unwrap();
    assert_eq!(seen, [Step::Checked, Step::Opened, Step::Moved]);
    s.assert_all_but(&[(ItemKind::World, "one")]);
}

/// Leaves what a delete killed while removing files leaves, and things that only look like it.
fn leave_leftovers(s: &Setup) {
    let folder = s.profile_folder();
    fs::create_dir_all(folder.join(".delete-0123456789abcdef/item/db")).unwrap();
    fs::create_dir_all(folder.join(".delete-empty")).unwrap();
    fs::create_dir_all(folder.join(".deleted")).unwrap();
    let target = s.data.join("target");
    fill(&target);
    symlink(&target, folder.join(".delete-link")).unwrap();
}

fn assert_only_leftovers_went(s: &Setup) {
    assert_eq!(s.beside_games(), [".delete-link", ".deleted"]);
    assert_whole(&s.data.join("target"));
}

#[test]
fn leftovers_are_removed_by_the_next_delete() {
    let s = Setup::new("leftovers-delete");
    leave_leftovers(&s);
    s.delete(ItemKind::BehaviorPack, "one").unwrap();
    assert_only_leftovers_went(&s);
}

#[test]
fn leftovers_are_removed_by_the_next_import() {
    let uuid = "0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70";
    for (name, bytes) in [
        ("a.mcworld", world_zip("", "A")),
        ("a.mcpack", pack_zip("", "A", uuid, "resources")),
    ] {
        let s = Setup::new(&format!("leftovers-{name}"));
        leave_leftovers(&s);
        let file = s.data.join(name);
        fs::write(&file, bytes).unwrap();
        import(&s.data, PROFILE, &file).unwrap();
        assert_only_leftovers_went(&s);
    }
}

#[test]
fn a_folder_a_delete_still_uses_is_left_alone_by_an_import_and_another_delete() {
    let s = Setup::new("in-use");
    let file = s.data.join("a.mcworld");
    fs::write(&file, world_zip("", "A")).unwrap();
    s.world_with(Step::Moved, || {
        let temp = s.beside_games();
        import(&s.data, PROFILE, &file).unwrap();
        s.delete(ItemKind::ResourcePack, "one").unwrap();
        assert_eq!(s.beside_games(), temp);
        assert_whole(&s.profile_folder().join(&temp[0]).join(ITEM));
    })
    .unwrap();
    assert_eq!(s.beside_games(), [""; 0]);
}

#[test]
fn a_files_removal_that_fails_leaves_the_item_deleted_and_is_tried_again() {
    let s = Setup::new("stuck");
    let locked = s.worlds().join("one/db");
    set_mode(&locked, 0o555);
    s.delete(ItemKind::World, "one").unwrap();
    assert_eq!(names(&s.worlds()), ["two"]);
    let left = s.beside_games();
    assert_eq!(left.len(), 1, "{left:?}");
    set_mode(&s.profile_folder().join(&left[0]).join("item/db"), 0o755);
    s.clean_up();
    s.assert_all_but(&[(ItemKind::World, "one")]);
}

#[test]
fn an_item_that_cannot_be_moved_stays_whole() {
    let s = Setup::new("immovable");
    set_mode(&s.worlds(), 0o555);
    let result = s.delete(ItemKind::World, "one");
    set_mode(&s.worlds(), 0o755);
    assert!(matches!(result, Err(ContentError::Write(_))), "{result:?}");
    s.assert_all_but(&[]);
}

#[test]
fn a_delete_waits_for_an_import_to_let_go_of_the_pack_folder() {
    let s = Setup::new("wait");
    let packs = s.items(PROFILE, ItemKind::ResourcePack);
    let held = File::open(&packs).unwrap();
    held.lock().unwrap();
    let (checked, is_checked) = mpsc::channel();
    let data = s.data.clone();
    let deleting = thread::spawn(move || {
        delete_with(&data, PROFILE, ItemKind::ResourcePack, "one", &mut |step| {
            checked.send(step).unwrap();
        })
    });
    assert_eq!(is_checked.recv().unwrap(), Step::Checked);
    // Long enough for a delete that does not wait to be over.
    assert!(is_checked.recv_timeout(Duration::from_millis(300)).is_err());
    assert_whole(&packs.join("one"));
    // An import trades the pack for its new version while it holds the lock.
    fs::remove_dir_all(packs.join("one")).unwrap();
    fill(&packs.join("one"));
    drop(held);
    deleting.join().unwrap().unwrap();
    s.assert_all_but(&[(ItemKind::ResourcePack, "one")]);
}

#[test]
fn the_folder_an_item_is_in_is_locked_from_the_check_to_the_rename_only() {
    let s = Setup::new("lock");
    let free = || File::open(s.worlds()).unwrap().try_lock().is_ok();
    delete_with(&s.data, PROFILE, ItemKind::World, "one", &mut |step| {
        assert_eq!(free(), step == Step::Checked, "{step:?}");
    })
    .unwrap();
    until(free);
}

#[test]
fn a_delete_is_refused_while_the_profiles_own_game_runs() {
    let s = Setup::new("playing");
    let game = FakeGame::start(&s.data, PROFILE);
    for kind in KINDS {
        let error = s.delete(kind, "one").unwrap_err();
        assert!(matches!(error, ContentError::Playing), "{error:?}");
    }
    s.assert_all_but(&[]);
    delete(&s.data, "p1", ItemKind::World, "one").unwrap();
    assert_eq!(names(&s.items("p1", ItemKind::World)), ["two"]);
    drop(game);
    s.delete(ItemKind::World, "one").unwrap();
    assert_eq!(names(&s.worlds()), ["two"]);
}

#[test]
fn a_game_that_starts_after_the_id_check_stops_the_delete() {
    for step in [Step::Checked, Step::Opened] {
        let s = Setup::new(&format!("playing-late-{step:?}"));
        let mut game = None;
        let result = s.world_with(step, || game = Some(FakeGame::start(&s.data, PROFILE)));
        assert!(matches!(result, Err(ContentError::Playing)), "{result:?}");
        s.assert_all_but(&[]);
    }
}

#[test]
fn a_running_game_that_cannot_be_told_stops_the_delete_without_a_path() {
    let s = Setup::new("bad-record");
    fs::write(s.data.join(crate::launch::RUNNING_FILE), b"not json").unwrap();
    let error = s.delete(ItemKind::World, "one").unwrap_err();
    let shown = format!("{error} {error:?}");
    assert!(matches!(error, ContentError::GameCheck(_)), "{shown}");
    assert!(!shown.contains(&*s.data.to_string_lossy()), "{shown}");
    s.assert_all_but(&[]);
}

/// It holds the pack folder's lock while it looks for a running game. An import waits for that lock with the lock on the
/// profiles held, and a profile's delete waits for that one with the claim held.
#[test]
fn a_delete_does_not_wait_for_the_claim_even_with_a_stale_record() {
    let s = Setup::new("claim-held");
    let _claim = crate::launch::claim(&s.data).unwrap();
    // No process has this start time, so the game it names is gone.
    let record = r#"{"schema":1,"pid":99999,"started":"never","profile":"p2","log":"/nowhere.log",
        "owner":99999,"owner_started":"never"}"#;
    fs::write(s.data.join(crate::launch::RUNNING_FILE), record).unwrap();
    let (sender, deleted) = mpsc::channel();
    let data = s.data.clone();
    thread::spawn(move || sender.send(delete(&data, PROFILE, ItemKind::ResourcePack, "one")));
    let result = deleted.recv_timeout(Duration::from_secs(20));
    result.expect("the delete waits for the claim").unwrap();
    s.assert_all_but(&[(ItemKind::ResourcePack, "one")]);
}
