use std::collections::HashSet;
use std::os::unix::fs::symlink;

use super::*;
use crate::content::archive::ArchiveError;
use crate::content::fixture::{FakeGame, LEVEL_DAT, pack_zip, world_zip, zip};
use crate::content::tests::{PROFILE, data_with_profiles, worlds_dir};
use crate::content::worlds;
use crate::paths;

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
    let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |_| {
        game = Some(FakeGame::start(&s.data, PROFILE));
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
