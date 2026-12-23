use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use super::*;
use crate::content::archive::{self, Limits};
use crate::content::fixture::{FakeGame, pack_zip, world_zip, zip};
use crate::content::import::tests::{Setup, names};
use crate::content::import::{Added, Imported, Step, import, import_with};
use crate::content::tests::PROFILE;
use crate::content::{ItemKind, packs};

const UUID: &str = "0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70";
const OTHER_UUID: &str = "1d0b7f3d-406c-4d9f-8e2b-3c4d5e6f7081";

fn manifest(name: &str, uuid: &str, module_types: &[&str]) -> Vec<u8> {
    let modules: Vec<_> = module_types
        .iter()
        .map(|module_type| serde_json::json!({"type": module_type}))
        .collect();
    serde_json::json!({"header": {"name": name, "uuid": uuid}, "modules": modules})
        .to_string()
        .into_bytes()
}

/// A resource pack with [`UUID`]: its manifest and one file called after `name`.
fn resource_pack(name: &str) -> Vec<u8> {
    zip(&[
        ("manifest.json", &manifest(name, UUID, &["resources"])),
        (name, b"x"),
    ])
}

fn try_import(s: &Setup, bytes: &[u8]) -> Result<Imported, ContentError> {
    import(&s.data, PROFILE, &s.file("picked.mcpack", bytes))
}

/// The one pack an import of `bytes` adds.
fn added(s: &Setup, bytes: &[u8]) -> Added {
    let imported = try_import(s, bytes).unwrap();
    let [added] = imported.added() else {
        panic!("{imported:?}");
    };
    added.clone()
}

fn folder(s: &Setup, kind: PackKind) -> PathBuf {
    s.profile_folder()
        .join("games/com.mojang")
        .join(kind.folder())
}

fn resource_packs(s: &Setup) -> PathBuf {
    folder(s, PackKind::ResourcePack)
}

/// Puts a resource pack in the folder `id`, holding one file called after `name` as [`resource_pack`]s do.
fn existing(s: &Setup, id: &str, name: &str, uuid: &str) -> PathBuf {
    let folder = resource_packs(s).join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manifest.json"),
        manifest(name, uuid, &["resources"]),
    )
    .unwrap();
    fs::write(folder.join(name), b"x").unwrap();
    folder
}

/// Every pack as `<id> <name>`, sorted, after checking that each is whole: its manifest and the file called after its
/// name, and nothing else.
fn whole_packs(s: &Setup) -> Vec<String> {
    let mut found: Vec<String> = packs(&s.data, PROFILE)
        .unwrap()
        .iter()
        .map(|pack| {
            let folder = folder(s, pack.kind()).join(pack.id());
            let mut wanted = ["manifest.json", pack.name()];
            wanted.sort();
            assert_eq!(names(&folder), wanted, "{}", pack.id());
            format!("{} {}", pack.id(), pack.name())
        })
        .collect();
    found.sort();
    found
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_pack_goes_to_the_folder_its_modules_name() {
    use PackKind::{BehaviorPack, ResourcePack};
    let cases: [(&[&str], PackKind); 8] = [
        (&["resources"], ResourcePack),
        (&["data"], BehaviorPack),
        (&["script"], BehaviorPack),
        (&["javascript"], BehaviorPack),
        (&["client_data"], BehaviorPack),
        (&["resources", "data"], BehaviorPack),
        (&["unheard_of", "script", "resources"], BehaviorPack),
        (&["unheard_of", "resources"], ResourcePack),
    ];
    for (n, (module_types, kind)) in cases.into_iter().enumerate() {
        for prefix in ["", "Some Folder/"] {
            let s = Setup::new(&format!("pack-kind-{n}-{}", prefix.len()));
            let added = added(
                &s,
                &zip(&[
                    (
                        &format!("{prefix}manifest.json"),
                        &manifest("\u{a7}aName", UUID, module_types),
                    ),
                    (&format!("{prefix}Name"), b"x"),
                ]),
            );
            assert_eq!(added.kind(), ItemKind::from(kind), "{module_types:?}");
            assert_eq!((added.id(), added.name()), (UUID, "Name"));
            assert_eq!(names(&folder(&s, kind)), [UUID], "{module_types:?}");
            assert_eq!(whole_packs(&s), [format!("{UUID} Name")]);
            s.assert_no_temp_folder();
        }
    }
}

#[test]
fn a_pack_of_another_kind_is_unsupported() {
    let s = Setup::new("pack-unsupported");
    for module_types in [
        &["skin_pack"][..],
        &["world_template"],
        &["Resources", " data"],
        &[],
    ] {
        let error = try_import(
            &s,
            &zip(&[("manifest.json", &manifest("A", UUID, module_types))]),
        )
        .unwrap_err();
        assert!(
            matches!(error, ContentError::Unsupported),
            "{module_types:?}: {error:?}"
        );
    }
    assert!(!s.profile_folder().join("games").exists());
    s.assert_no_temp_folder();
}

#[test]
fn a_pack_without_a_manifest_or_a_uuid_in_text_form_is_not_content() {
    let s = Setup::new("pack-not-content");
    let mut cases = vec![
        ("no manifest", zip(&[("a.txt", b"")])),
        ("a world", world_zip("", "World")),
        ("too deep", pack_zip("a/b/", "A", UUID, "resources")),
        ("not JSON", zip(&[("manifest.json", b"{")])),
        (
            "no header",
            zip(&[("manifest.json", b"{\"modules\": [{\"type\": \"data\"}]}")]),
        ),
        ("not a zip", b"not a zip".to_vec()),
    ];
    for uuid in [
        "",
        "..",
        "../../../../../../../../../../../../x",
        "0c9a6e2c3f5b4c8e9d1a2b3c4d5e6f70",
        "{0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70}",
        "0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f7",
        "0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f7g",
        "0c9a6e2c-3f5b-4c8e-9d1a/2b3c4d5e6f70",
        "0c9a6e2-c3f5b-4c8e-9d1a-2b3c4d5e6f70",
        // Cleaning, as for the listing, would make each of these a uuid.
        " 0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70",
        "\u{a7}a0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70",
        "0c9a6e2c\u{200b}-3f5b-4c8e-9d1a-2b3c4d5e6f70",
        "0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70\n",
    ] {
        cases.push((uuid, pack_zip("", "A", uuid, "resources")));
    }
    for (case, bytes) in cases {
        let error = try_import(&s, &bytes).unwrap_err();
        assert!(
            matches!(error, ContentError::NotContent),
            "{case:?}: {error:?}"
        );
    }
    assert!(!s.profile_folder().join("games").exists());
    s.assert_no_temp_folder();
}

#[test]
fn a_uuid_in_capitals_names_the_same_folder() {
    let s = Setup::new("pack-capitals");
    let capitals = UUID.to_uppercase();
    let first = added(&s, &pack_zip("", "A", &capitals, "resources"));
    assert_eq!(first.id(), UUID);
    let second = added(&s, &pack_zip("", "B", UUID, "resources"));
    assert_eq!((second.id(), second.name()), (UUID, "B"));
    assert_eq!(names(&resource_packs(&s)), [UUID]);
}

#[test]
fn an_import_replaces_the_pack_with_its_uuid_and_nothing_else() {
    let s = Setup::new("pack-replace");
    existing(&s, "other", "Other", OTHER_UUID);
    let behavior = folder(&s, PackKind::BehaviorPack).join("bp");
    fs::create_dir_all(&behavior).unwrap();
    fs::write(
        behavior.join("manifest.json"),
        manifest("Bp", UUID, &["data"]),
    )
    .unwrap();
    fs::write(behavior.join("Bp"), b"x").unwrap();
    let elsewhere = s.data.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(
        elsewhere.join("manifest.json"),
        manifest("L", UUID, &["resources"]),
    )
    .unwrap();
    symlink(&elsewhere, resource_packs(&s).join("link")).unwrap();

    for name in ["First", "Second", "First"] {
        let added = added(&s, &resource_pack(name));
        assert_eq!((added.id(), added.name()), (UUID, name));
        assert_eq!(
            whole_packs(&s),
            [
                format!("{UUID} {name}"),
                "bp Bp".to_owned(),
                "other Other".to_owned()
            ]
        );
        s.assert_no_temp_folder();
    }
    assert_eq!(names(&resource_packs(&s)), [UUID, "link", "other"]);
    assert_eq!(names(&elsewhere), ["manifest.json"]);
}

#[test]
fn packs_with_the_uuid_are_replaced_whatever_their_folders_are_called() {
    let s = Setup::new("pack-any-folder");
    existing(&s, "a", "Old A", UUID);
    existing(&s, "b", "Old B", &UUID.to_uppercase());
    added(&s, &resource_pack("New"));
    assert_eq!(whole_packs(&s), [format!("{UUID} New")]);

    existing(&s, "a", "Old A", UUID);
    existing(&s, "b", "Old B", UUID);
    added(&s, &resource_pack("Newer"));
    assert_eq!(whole_packs(&s), [format!("{UUID} Newer")]);
    assert_eq!(names(&resource_packs(&s)), [UUID]);
    s.assert_no_temp_folder();
}

#[test]
fn a_pack_whose_uuid_only_reads_the_same_once_cleaned_is_left_alone() {
    let s = Setup::new("pack-uuid-uncleaned");
    existing(&s, "a", "Coded", &format!("\u{a7}a{UUID}"));
    existing(&s, "b", "Spaced", &format!("  {UUID} "));
    existing(&s, "c", "Same", &UUID.to_uppercase());
    added(&s, &resource_pack("New"));
    assert_eq!(
        whole_packs(&s),
        [
            format!("{UUID} New"),
            "a Coded".to_owned(),
            "b Spaced".to_owned()
        ]
    );
}

#[test]
fn something_else_with_the_uuids_name_is_left_alone() {
    let s = Setup::new("pack-name-taken");
    existing(&s, UUID, "Other", OTHER_UUID);
    fs::write(resource_packs(&s).join(format!("{UUID}-2")), b"kept").unwrap();
    for name in ["First", "Second", "Third"] {
        let added = added(&s, &resource_pack(name));
        assert_eq!(
            whole_packs(&s),
            [format!("{UUID} Other"), format!("{UUID}-3 {name}")]
        );
        assert_eq!(added.id(), format!("{UUID}-3"));
    }
    assert_eq!(
        fs::read(resource_packs(&s).join(format!("{UUID}-2"))).unwrap(),
        b"kept"
    );
}

/// What `packs` lists at each rename an import of the pack `New` does, which is what a kill there would leave: the
/// next import's cleanup removes temp folders only.
fn seen_at_each_move(s: &Setup) -> Vec<Vec<String>> {
    let file = s.file("new.mcpack", &resource_pack("New"));
    let mut seen = Vec::new();
    import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if !matches!(step, Step::Unpacking(_)) {
            seen.push(whole_packs(s));
        }
    })
    .unwrap();
    seen
}

#[test]
fn a_kill_at_any_point_leaves_the_old_pack_or_the_new_one() {
    let new = format!("{UUID} New");
    let s = Setup::new("pack-kill-same-folder");
    existing(&s, UUID, "Old", UUID);
    assert_eq!(
        seen_at_each_move(&s),
        [vec![format!("{UUID} Old")], vec![new.clone()]]
    );

    let s = Setup::new("pack-kill-other-folder");
    existing(&s, "a", "Old", UUID);
    assert_eq!(
        seen_at_each_move(&s),
        [
            vec!["a Old".to_owned()],
            vec![new.clone(), "a Old".to_owned()],
            vec![new.clone()]
        ]
    );

    let s = Setup::new("pack-kill-both");
    existing(&s, UUID, "Old", UUID);
    existing(&s, "a", "Older", UUID);
    assert_eq!(
        seen_at_each_move(&s),
        [
            vec![format!("{UUID} Old"), "a Older".to_owned()],
            vec![new.clone(), "a Older".to_owned()],
            vec![new]
        ]
    );
}

/// The one rename that trades two packs is a single step to the file system, which the steps above cannot show.
///
/// Nothing is deleted while the watcher looks: a look that has found the old folder and is overtaken by both the
/// rename and that folder's deletion reports it missing, although the name was never free.
#[test]
fn the_packs_folder_never_goes_missing_while_two_packs_trade_places() {
    let s = Setup::new("pack-watched");
    let folder = existing(&s, UUID, "Old", UUID);
    let temp = s.data.join("temp");
    fs::create_dir(&temp).unwrap();
    let done = AtomicBool::new(false);
    let (looks, missing) = thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let (mut looks, mut missing) = (0u32, 0u32);
            while !done.load(Ordering::Relaxed) {
                looks += 1;
                missing += u32::from(!folder.is_dir());
            }
            (looks, missing)
        });
        let swaps: io::Result<Vec<String>> = (0..500)
            .map(|n| {
                let waiting = temp.join(n.to_string());
                fs::create_dir(&waiting)?;
                let replaced = vec![(UUID.to_owned(), folder.clone())];
                let packs = resource_packs(&s);
                let mut reached = |_| {};
                let mut moves = Moves::new(&mut reached);
                swap(&waiting, &packs, UUID, replaced, &temp, &mut moves)
            })
            .collect();
        done.store(true, Ordering::Relaxed);
        assert_eq!(swaps.unwrap(), [UUID; 500]);
        watcher.join().unwrap()
    });
    assert!(looks > 0);
    assert_eq!(missing, 0, "missing in some of {looks} looks");
}

#[test]
fn a_pack_that_cannot_be_moved_out_puts_everything_back() {
    // With and without a pack in the folder the new one takes, as the first move differs.
    for (case, at_uuid) in [("exchange", true), ("rename", false)] {
        let s = Setup::new(&format!("pack-undo-{case}"));
        if at_uuid {
            existing(&s, UUID, "Old", UUID);
        }
        let mut stuck = Vec::new();
        for id in ["a", "b", "c"] {
            existing(&s, id, "Older", UUID);
        }
        let before = whole_packs(&s);
        let file = s.file("new.mcpack", &resource_pack("New"));
        let mut moves = 0;
        let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
            // A kill while everything is moved back leaves a whole pack too.
            assert!(!whole_packs(&s).is_empty(), "{case}");
            if step != Step::Moved {
                return;
            }
            moves += 1;
            if moves == 2 {
                // Another import cleans up what no running import holds. It must leave the packs on their way out.
                archive::remove_leftovers(&s.profile_folder());
                // A folder cannot be moved to another parent without write permission on it.
                for id in ["a", "b", "c"] {
                    let folder = resource_packs(&s).join(id);
                    if folder.exists() {
                        set_mode(&folder, 0o555);
                        stuck.push(folder);
                    }
                }
            }
        })
        .unwrap_err();
        assert!(matches!(error, ContentError::Write(_)), "{case}: {error:?}");
        // Two moves, and the same two back.
        assert_eq!((moves, stuck.len()), (4, 2), "{case}");
        assert_eq!(whole_packs(&s), before, "{case}");
        for folder in stuck {
            set_mode(&folder, 0o755);
        }
        s.assert_no_temp_folder();

        import(&s.data, PROFILE, &file).unwrap();
        assert_eq!(whole_packs(&s), [format!("{UUID} New")], "{case}");
    }
}

#[test]
fn a_first_move_that_fails_changes_nothing() {
    let s = Setup::new("pack-first-move");
    let old = existing(&s, UUID, "Old", UUID);
    existing(&s, "a", "Older", UUID);
    let before = whole_packs(&s);
    set_mode(&old, 0o555);
    let error = try_import(&s, &resource_pack("New")).unwrap_err();
    set_mode(&old, 0o755);
    assert!(matches!(error, ContentError::Write(_)), "{error:?}");
    assert_eq!(whole_packs(&s), before);
    s.assert_no_temp_folder();
}

#[test]
fn the_new_pack_stays_when_the_old_one_cannot_be_put_back() {
    let s = Setup::new("pack-stuck");
    existing(&s, UUID, "Old", UUID);
    existing(&s, "a", "Older", UUID);
    let file = s.file("new.mcpack", &resource_pack("New"));
    let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if step == Step::Moved {
            set_mode(&resource_packs(&s), 0o555);
        }
    })
    .unwrap_err();
    set_mode(&resource_packs(&s), 0o755);
    assert!(matches!(error, ContentError::Write(_)), "{error:?}");
    assert_eq!(
        whole_packs(&s),
        [format!("{UUID} New"), "a Older".to_owned()]
    );
    s.assert_no_temp_folder();
}

#[test]
fn imports_of_one_pack_at_the_same_time_leave_one_whole_pack() {
    let s = Setup::new("pack-at-once");
    existing(&s, "a", "Old", UUID);
    let files =
        ["A", "B", "C", "D"].map(|name| s.file(&format!("{name}.mcpack"), &resource_pack(name)));
    thread::scope(|scope| {
        for file in &files {
            scope.spawn(|| {
                for _ in 0..5 {
                    import(&s.data, PROFILE, file).unwrap();
                }
            });
        }
    });
    let left = whole_packs(&s);
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(names(&resource_packs(&s)), [UUID]);
    s.assert_no_temp_folder();
}

/// Two imports that take the same locks in different orders would wait for each other for ever.
#[test]
fn an_import_waiting_for_one_pack_folder_does_not_hold_a_later_one() {
    let s = Setup::new("pack-lock-order");
    let [first, second] = ["a", "b"].map(|name| {
        let folder = s.data.join(name);
        fs::create_dir(&folder).unwrap();
        folder
    });
    let held = File::open(&first).unwrap();
    held.lock().unwrap();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| lock([&*second, &*first, &*second].into_iter()).unwrap());
        // Long enough for the other thread to take `b`, were it to start there.
        thread::sleep(Duration::from_millis(200));
        let waited = !waiting.is_finished();
        let second_free = File::open(&second).unwrap().try_lock();
        // Before any check, as the thread would never end after a failed one.
        held.unlock().unwrap();
        assert_eq!(waiting.join().unwrap().len(), 2);
        assert!(waited);
        second_free.unwrap();
    });
}

#[test]
fn a_running_game_keeps_the_pack_it_has() {
    let s = Setup::new("pack-playing");
    existing(&s, UUID, "Old", UUID);
    let before = whole_packs(&s);
    let file = s.file("new.mcpack", &resource_pack("New"));
    let mut game = None;
    let late = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if step == Step::Unpacked {
            game = Some(FakeGame::start(&s.data, PROFILE));
        }
    })
    .unwrap_err();
    // Reading this file would give `NotContent`.
    let early = try_import(&s, b"not a zip").unwrap_err();
    for error in [late, early] {
        assert!(matches!(error, ContentError::Playing), "{error:?}");
    }
    assert_eq!(whole_packs(&s), before);
    s.assert_no_temp_folder();

    drop(game);
    import(&s.data, PROFILE, &file).unwrap();
    assert_eq!(whole_packs(&s), [format!("{UUID} New")]);
}

#[test]
fn a_linked_pack_folder_is_refused_and_nothing_is_changed_through_it() {
    for (kind, module_type) in [
        (PackKind::ResourcePack, "resources"),
        (PackKind::BehaviorPack, "data"),
    ] {
        let s = Setup::new(&format!("pack-linked-{module_type}"));
        let target = s.data.join("target");
        fs::create_dir_all(target.join("a")).unwrap();
        let old = manifest("Old", UUID, &[module_type]);
        fs::write(target.join("a/manifest.json"), &old).unwrap();
        let link = folder(&s, kind);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&target, &link).unwrap();
        let error = try_import(&s, &pack_zip("", "New", UUID, module_type)).unwrap_err();
        assert!(
            matches!(error, ContentError::LinkedFolder { folder } if folder == kind.folder()),
            "{error:?}"
        );
        assert_eq!(names(&target), ["a"]);
        assert_eq!(fs::read(target.join("a/manifest.json")).unwrap(), old);
        s.assert_no_temp_folder();
    }
}
