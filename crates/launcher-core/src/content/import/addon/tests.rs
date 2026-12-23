use std::collections::BTreeMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use super::*;
use crate::content::archive::ArchiveError;
use crate::content::fixture::{
    FakeGame, LEVEL_DAT, pack_zip, stating, with_comment, world_zip, zip, zip64,
};
use crate::content::import::tests::{Setup, names};
use crate::content::import::{Imported, Step, import, import_with};
use crate::content::tests::{MANIFESTS_READ, PROFILE};
use crate::content::{packs, worlds};

const RESOURCE: &str = "0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70";
const BEHAVIOR: &str = "1d0b7f3d-406c-4d9f-8e2b-3c4d5e6f7081";

fn resource_pack(name: &str) -> Vec<u8> {
    pack_zip("", name, RESOURCE, "resources")
}

fn behavior_pack(name: &str) -> Vec<u8> {
    pack_zip("", name, BEHAVIOR, "data")
}

fn manifest(name: &str, uuid: &str, module_type: &str) -> Vec<u8> {
    serde_json::json!({"header": {"name": name, "uuid": uuid}, "modules": [{"type": module_type}]})
        .to_string()
        .into_bytes()
}

/// A file's name in an archive, and what it holds.
type ZipFile<'a> = (&'a str, &'a [u8]);

fn addon_file(s: &Setup, entries: &[(&str, &[u8])]) -> PathBuf {
    s.file("picked.mcaddon", &zip(entries))
}

fn try_import(s: &Setup, entries: &[(&str, &[u8])]) -> Result<Imported, ContentError> {
    import(&s.data, PROFILE, &addon_file(s, entries))
}

fn game_folder(s: &Setup, name: &str) -> PathBuf {
    s.profile_folder().join("games/com.mojang").join(name)
}

/// What the profile lists: `<kind folder>/<id> <name>` for a pack, `world <name>` for a world, sorted.
fn listed(s: &Setup) -> Vec<String> {
    let packs = packs(&s.data, PROFILE).unwrap();
    let packs = packs
        .iter()
        .map(|pack| format!("{}/{} {}", pack.kind().folder(), pack.id(), pack.name()));
    let worlds = worlds(&s.data, PROFILE).unwrap();
    let worlds = worlds.iter().map(|world| format!("world {}", world.name()));
    let mut listed: Vec<String> = packs.chain(worlds).collect();
    listed.sort();
    listed
}

/// Every file in the profile's game folders and what it holds, and every folder.
fn game_files(s: &Setup) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut left = vec![s.profile_folder().join("games")];
    while let Some(path) = left.pop() {
        if path.is_dir() {
            left.extend(names(&path).iter().map(|name| path.join(name)));
            found.insert(path, None);
        } else if let Ok(bytes) = fs::read(&path) {
            found.insert(path, Some(bytes));
        }
    }
    found
}

/// Gives the profile a world, a resource pack in the folder its uuid names, and a behaviour pack in another folder.
fn with_old_content(s: &Setup) {
    for (name, bytes) in [
        ("old.mcworld", world_zip("", "Old World")),
        ("old-r.mcpack", resource_pack("Old R")),
        ("old-b.mcpack", behavior_pack("Old B")),
    ] {
        import(&s.data, PROFILE, &s.file(name, &bytes)).unwrap();
    }
    let packs = game_folder(s, "behavior_packs");
    fs::rename(packs.join(BEHAVIOR), packs.join("mine")).unwrap();
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn small(max_entries: u64, max_file_bytes: u64, max_total_bytes: u64) -> Limits {
    Limits {
        max_entries,
        max_file_bytes,
        max_total_bytes,
    }
}

#[test]
fn each_nested_file_and_each_pack_folder_at_the_root_is_an_item() {
    let s = Setup::new("addon-items");
    const THIRD: &str = "2e1c8a4e-517d-4ea0-9f3c-4d5e6f708192";
    let imported = try_import(
        &s,
        &[
            ("e.McWorld", &world_zip("Folder/", "World")),
            ("d.mcpack", &resource_pack("R")),
            (
                "c.mcpack",
                &pack_zip("Folder/", "R Too", THIRD, "resources"),
            ),
            ("b/manifest.json", &manifest("B", BEHAVIOR, "data")),
            ("b/scripts/main.js", b"x"),
            // None of these is an item.
            ("a world/level.dat", LEVEL_DAT),
            ("deep/b/manifest.json", b"not JSON"),
            ("deep/bad.mcpack", b"not a zip"),
            ("inner.mcaddon", b"not a zip"),
            ("folder.mcpack/file", b"x"),
            ("read me.txt", b"x"),
            ("mcpack", b"x"),
            ("._d.mcpack", b"not a zip"),
            (".hidden/manifest.json", b"not JSON"),
        ],
    )
    .unwrap();
    let added: Vec<_> = imported
        .added()
        .iter()
        .map(|added| (added.kind().as_str(), added.name()))
        .collect();
    assert_eq!(
        added,
        [
            ("behavior_pack", "B"),
            ("resource_pack", "R Too"),
            ("resource_pack", "R"),
            ("world", "World")
        ]
    );
    assert_eq!(
        listed(&s),
        [
            format!("behavior_packs/{BEHAVIOR} B"),
            format!("resource_packs/{RESOURCE} R"),
            format!("resource_packs/{THIRD} R Too"),
            "world World".to_owned()
        ]
    );
    assert_eq!(
        names(&game_folder(&s, "behavior_packs").join(BEHAVIOR)),
        ["manifest.json", "scripts"]
    );
    assert_eq!(
        names(&game_folder(&s, "minecraftWorlds")),
        [imported.added()[3].id()]
    );
    s.assert_no_temp_folder();
}

#[test]
fn a_manifest_at_the_root_makes_the_whole_file_one_pack() {
    let s = Setup::new("addon-root");
    let imported = try_import(
        &s,
        &[
            ("manifest.json", &manifest("Whole", RESOURCE, "resources")),
            ("b/manifest.json", &manifest("B", BEHAVIOR, "data")),
            ("inner.mcpack", b"not a zip"),
        ],
    )
    .unwrap();
    assert_eq!(imported.added().len(), 1);
    assert_eq!(listed(&s), [format!("resource_packs/{RESOURCE} Whole")]);
    assert_eq!(
        names(&game_folder(&s, "resource_packs").join(RESOURCE)),
        ["b", "inner.mcpack", "manifest.json"]
    );
    s.assert_no_temp_folder();
}

/// The add-on's folder as Finder and `ditto` compress it. Finder's archives are the ones with a `__MACOSX` folder.
#[test]
fn a_folder_compressed_with_ditto_is_imported() {
    for (case, options) in [
        ("plain", &["-c", "-k", "--keepParent"][..]),
        ("finder", &["-c", "-k", "--sequesterRsrc", "--keepParent"]),
    ] {
        let s = Setup::new(&format!("addon-ditto-{case}"));
        let folder = s.data.join("My Add-on");
        fs::create_dir_all(folder.join("b")).unwrap();
        let resource = folder.join("r.mcpack");
        fs::write(&resource, resource_pack("R")).unwrap();
        fs::write(
            folder.join("b/manifest.json"),
            manifest("B", BEHAVIOR, "data"),
        )
        .unwrap();
        fs::write(folder.join("w.mcworld"), world_zip("", "World")).unwrap();
        // Metadata, which macOS keeps in a `._` file in the archive.
        for path in [&folder, &resource] {
            run(Command::new("/usr/bin/xattr")
                .args(["-w", "com.example.note", "x"])
                .arg(path));
        }
        let file = s.data.join("My Add-on.mcaddon");
        run(Command::new("/usr/bin/ditto")
            .args(options)
            .args([&folder, &file]));
        let bytes = fs::read(&file).unwrap();
        let has = |name: &[u8]| bytes.windows(name.len()).any(|found| found == name);
        assert!(has(b"/._r.mcpack"), "{case}");
        assert_eq!(has(b"__MACOSX/"), case == "finder");

        import(&s.data, PROFILE, &file).unwrap();
        assert_eq!(
            listed(&s),
            [
                format!("behavior_packs/{BEHAVIOR} B"),
                format!("resource_packs/{RESOURCE} R"),
                "world World".to_owned()
            ],
            "{case}"
        );
        s.assert_no_temp_folder();
    }
}

fn run(command: &mut Command) {
    let status = command.status().unwrap();
    assert!(status.success(), "{command:?}: {status}");
}

#[test]
fn the_only_folder_is_looked_into_when_the_root_has_no_item() {
    let resource = resource_pack("R");
    let behavior = manifest("B", BEHAVIOR, "data");
    let nested = zip(&[("x.mcpack", &resource)]);
    let both: &[_] = &[
        format!("behavior_packs/{BEHAVIOR} B"),
        format!("resource_packs/{RESOURCE} R"),
    ];
    let cases: [(&str, &[ZipFile], &[String]); 4] = [
        (
            "beside what is no folder to look into",
            &[
                ("Add-on/b/manifest.json", &behavior),
                ("Add-on/r.mcpack", &resource),
                ("Add-on/deeper/bad.mcpack", b"not a zip"),
                ("Add-on/._r.mcpack", b"not a zip"),
                ("__MACOSX/Add-on/._r.mcpack", b"not a zip"),
                (".hidden/bad.mcpack", b"not a zip"),
                ("read me.txt", b"x"),
                ("inner.mcaddon", &nested),
            ],
            both,
        ),
        (
            "named like a pack",
            &[
                ("Add-on.mcpack/b/manifest.json", &behavior),
                ("Add-on.mcpack/r.mcpack", &resource),
            ],
            both,
        ),
        (
            "with an item at the root",
            &[
                ("Add-on/bad.mcpack", b"not a zip"),
                ("b/manifest.json", &behavior),
            ],
            &both[..1],
        ),
        (
            "with a file at the root that is an item",
            &[
                ("Add-on/b/manifest.json", &behavior),
                ("r.mcpack", &resource),
            ],
            &both[1..],
        ),
    ];
    for (n, (case, entries, wanted)) in cases.into_iter().enumerate() {
        let s = Setup::new(&format!("addon-only-folder-{n}"));
        try_import(&s, entries).unwrap();
        assert_eq!(listed(&s), wanted, "{case}");
        s.assert_no_temp_folder();
    }
}

#[test]
fn an_item_in_the_only_folder_that_cannot_be_added_refuses_the_addon() {
    let s = Setup::new("addon-only-folder-bad");
    with_old_content(&s);
    let before = game_files(&s);
    let (resource, skins) = (
        resource_pack("R"),
        pack_zip("", "Skins", BEHAVIOR, "skin_pack"),
    );
    let twin = manifest("Twin", RESOURCE, "resources");
    for (name, bytes) in [("s.mcpack", &skins), ("twin/manifest.json", &twin)] {
        let name = format!("Add-on/{name}");
        let error = try_import(&s, &[("Add-on/r.mcpack", &resource), (&name, bytes)]).unwrap_err();
        assert!(
            matches!(
                error,
                ContentError::Unsupported | ContentError::RepeatedPack
            ),
            "{name}: {error:?}"
        );
        assert_eq!(game_files(&s), before, "{name}");
        s.assert_no_temp_folder();
    }
}

#[test]
fn a_pack_file_in_a_pack_file_in_an_addon_stays_packed() {
    let inner = behavior_pack("Inner");
    let outer = zip(&[
        ("manifest.json", &manifest("Outer", RESOURCE, "resources")),
        ("inner.mcpack", &inner),
    ]);
    for (n, name) in ["outer.mcpack", "Add-on/outer.mcpack"]
        .into_iter()
        .enumerate()
    {
        let s = Setup::new(&format!("addon-packed-{n}"));
        try_import(&s, &[(name, &outer)]).unwrap();
        assert_eq!(listed(&s), [format!("resource_packs/{RESOURCE} Outer")]);
        let pack = game_folder(&s, "resource_packs").join(RESOURCE);
        assert_eq!(names(&pack), ["inner.mcpack", "manifest.json"]);
        assert_eq!(fs::read(pack.join("inner.mcpack")).unwrap(), inner);
        s.assert_no_temp_folder();
    }
}

#[test]
fn an_addon_without_an_item_is_not_content() {
    let s = Setup::new("addon-empty");
    let pack = resource_pack("R");
    let inner = zip(&[("r.mcpack", &pack)]);
    let behavior = manifest("B", BEHAVIOR, "data");
    let cases: [&[(&str, &[u8])]; 9] = [
        &[],
        &[("read me.txt", b"x")],
        &[("deep/er/b/manifest.json", &behavior)],
        &[("deep/er/r.mcpack", &pack)],
        &[("one/b/manifest.json", &behavior), ("two/file", b"x")],
        &[("one/r.mcpack", &pack), ("two/b/manifest.json", &behavior)],
        &[(".hidden/r.mcpack", &pack)],
        &[("inner.mcaddon", &inner)],
        &[("manifest.json/file", b"x")],
    ];
    for entries in cases {
        let error = try_import(&s, entries).unwrap_err();
        assert!(matches!(error, ContentError::NotContent), "{error:?}");
    }
    let file = s.file("text.mcaddon", b"not a zip");
    let error = import(&s.data, PROFILE, &file).unwrap_err();
    assert!(matches!(error, ContentError::NotContent), "{error:?}");
    assert!(!s.profile_folder().join("games").exists());
    s.assert_no_temp_folder();
}

#[test]
fn one_item_that_cannot_be_added_leaves_the_game_folders_unchanged() {
    let s = Setup::new("addon-bad-item");
    with_old_content(&s);
    let before = game_files(&s);
    let world = world_zip("", "World");
    let (resource, behavior) = (resource_pack("R"), behavior_pack("B"));
    let skins = pack_zip("", "Skins", BEHAVIOR, "skin_pack");
    // An archive in an archive in the add-on.
    let two_deep = zip(&[("b.mcpack", &behavior)]);
    let skins_manifest = manifest("Skins", BEHAVIOR, "skin_pack");
    let no_uuid = manifest("B", "not a uuid", "data");
    let bad: [(&str, &[u8], bool); 8] = [
        ("skins.mcpack", &skins, true),
        ("skins/manifest.json", &skins_manifest, true),
        ("b.mcpack", &two_deep, false),
        ("b.mcpack", b"not a zip", false),
        ("b.mcpack", &world, false),
        ("b.mcworld", &behavior, false),
        ("b/manifest.json", &no_uuid, false),
        ("b/manifest.json", b"not JSON", false),
    ];
    for (name, bytes, unsupported) in bad {
        // Checked before the good items, and after them.
        for prefix in ["0", "z"] {
            let name = format!("{prefix}{name}");
            let error = try_import(
                &s,
                &[
                    ("r.mcpack", &resource),
                    ("w.mcworld", &world),
                    (&name, bytes),
                ],
            )
            .unwrap_err();
            assert!(
                match error {
                    ContentError::Unsupported => unsupported,
                    ContentError::NotContent => !unsupported,
                    _ => false,
                },
                "{name}: {error:?}"
            );
            assert_eq!(game_files(&s), before, "{name}");
            s.assert_no_temp_folder();
        }
    }
}

#[test]
fn two_packs_of_one_kind_with_one_uuid_are_refused() {
    let s = Setup::new("addon-repeated");
    with_old_content(&s);
    let before = game_files(&s);
    let capitals = manifest("Twin", &RESOURCE.to_uppercase(), "resources");
    let error = try_import(
        &s,
        &[
            ("a/manifest.json", &capitals),
            ("b.mcpack", &behavior_pack("B")),
            ("c.mcpack", &resource_pack("R")),
        ],
    )
    .unwrap_err();
    assert!(matches!(error, ContentError::RepeatedPack), "{error:?}");
    assert_eq!(game_files(&s), before);
    s.assert_no_temp_folder();
}

#[test]
fn a_resource_and_a_behavior_pack_can_share_a_uuid() {
    let s = Setup::new("addon-shared-uuid");
    try_import(
        &s,
        &[
            ("b.mcpack", &pack_zip("", "B", RESOURCE, "data")),
            ("r.mcpack", &resource_pack("R")),
        ],
    )
    .unwrap();
    assert_eq!(
        listed(&s),
        [
            format!("behavior_packs/{RESOURCE} B"),
            format!("resource_packs/{RESOURCE} R")
        ]
    );
}

#[test]
fn the_limits_hold_for_all_the_archives_together() {
    let s = Setup::new("addon-limits");
    let pack = |uuid: &str| {
        zip(&[
            ("manifest.json", &manifest("P", uuid, "resources")),
            ("a/b/file", &[7; 5000]),
        ])
    };
    let (first, second) = (pack(RESOURCE), pack(BEHAVIOR));
    let file = addon_file(&s, &[("1.mcpack", &first), ("2.mcpack", &second)]);
    let unpacked_bytes = |uuid| 5000 + manifest("P", uuid, "resources").len() as u64;
    let total =
        (first.len() + second.len()) as u64 + unpacked_bytes(RESOURCE) + unpacked_bytes(BEHAVIOR);
    let largest = first.len().max(second.len()).max(5000) as u64;
    let try_within = |limits: &Limits| import_with(&s.data, PROFILE, &file, limits, &mut |_| {});

    for (limits, wanted) in [
        (small(6, largest, total - 1), "bytes"),
        (small(5, largest, total), "entries"),
    ] {
        let Err(ContentError::Archive(error)) = try_within(&limits) else {
            panic!("not refused: {wanted}");
        };
        let as_wanted = match *error {
            ArchiveError::TooLarge { limit } => wanted == "bytes" && limit == total - 1,
            ArchiveError::TooManyEntries { limit } => wanted == "entries" && limit == 5,
            _ => false,
        };
        assert!(as_wanted, "{wanted}: {error:?}");
        assert!(!s.profile_folder().join("games").exists(), "{wanted}");
        s.assert_no_temp_folder();
    }
    try_within(&small(6, largest, total)).unwrap();
    assert_eq!(listed(&s).len(), 2);
}

#[test]
fn the_folders_of_all_the_archives_count_together() {
    let s = Setup::new("addon-folder-limit");
    let pack = |uuid: &str| {
        zip(&[
            ("manifest.json", &manifest("P", uuid, "resources")),
            ("a/b/c/d/file", b""),
        ])
    };
    let file = addon_file(
        &s,
        &[("1.mcpack", &pack(RESOURCE)), ("2.mcpack", &pack(BEHAVIOR))],
    );
    let try_within = |max_entries| {
        let limits = small(max_entries, 1 << 20, 1 << 20);
        import_with(&s.data, PROFILE, &file, &limits, &mut |_| {})
    };
    let error = try_within(7).unwrap_err();
    assert!(
        matches!(&error, ContentError::Archive(error) if matches!(**error, ArchiveError::TooManyFolders { limit: 7 })),
        "{error:?}"
    );
    assert!(!s.profile_folder().join("games").exists());
    try_within(8).unwrap();
}

#[test]
fn an_inner_archive_or_a_file_in_it_over_the_file_limit_is_refused() {
    let s = Setup::new("addon-file-limit");
    let inner = resource_pack("R");
    let bomb = zip(&[
        ("manifest.json", &manifest("B", BEHAVIOR, "data")),
        ("zeros", &[0; 100_000]),
    ]);
    assert!(bomb.len() < 10_000);
    // The file over the limit is the archive in the add-on, then a file in that archive.
    for (bytes, limit) in [(&inner, inner.len() as u64 - 1), (&bomb, 10_000)] {
        let file = addon_file(&s, &[("a.txt", b""), ("b.mcpack", bytes)]);
        let limits = small(100, limit, 1 << 30);
        let error = import_with(&s.data, PROFILE, &file, &limits, &mut |_| {}).unwrap_err();
        assert!(
            matches!(
                &error,
                ContentError::Archive(error)
                    if matches!(**error, ArchiveError::FileTooLarge { entry: 1, limit: l } if l == limit)
            ),
            "{error:?}"
        );
        assert!(!s.profile_folder().join("games").exists());
        s.assert_no_temp_folder();
    }
}

#[test]
fn an_inner_archive_with_a_false_or_too_large_count_is_refused() {
    let s = Setup::new("addon-false-count");
    let inner = resource_pack("R");
    let cases = [
        ("too many", stating(inner.clone(), 60_000), false),
        ("too few", stating(inner.clone(), 1), false),
        (
            "zip64, too many",
            zip64(inner.clone(), Some(20_000_000)),
            true,
        ),
        ("zip64, too few", zip64(inner.clone(), Some(1)), false),
    ];
    for (case, bytes, over_limit) in cases {
        let error = try_import(&s, &[("r.mcpack", &bytes)]).unwrap_err();
        assert!(
            match &error {
                ContentError::Archive(error) =>
                    over_limit && matches!(**error, ArchiveError::TooManyEntries { limit: 100_000 }),
                ContentError::NotContent => !over_limit,
                _ => false,
            },
            "{case}: {error:?}"
        );
        assert!(!s.profile_folder().join("games").exists(), "{case}");
        s.assert_no_temp_folder();
    }
}

#[test]
fn archives_with_a_comment_or_a_zip64_record_are_imported() {
    let s = Setup::new("addon-comment");
    let addon = zip(&[
        ("r.mcpack", &with_comment(resource_pack("R"), b"by hand")),
        ("b.mcpack", &zip64(behavior_pack("B"), None)),
    ]);
    for addon in [with_comment(addon.clone(), b"by hand"), zip64(addon, None)] {
        import(&s.data, PROFILE, &s.file("picked.mcaddon", &addon)).unwrap();
        assert_eq!(listed(&s).len(), 2);
    }
}

/// An add-on that adds a world and replaces both packs of [`with_old_content`], the resource pack first.
fn replacing_addon(s: &Setup) -> PathBuf {
    addon_file(
        s,
        &[
            ("a.mcworld", &world_zip("", "New World")),
            ("b.mcpack", &resource_pack("New R")),
            ("c.mcpack", &behavior_pack("New B")),
        ],
    )
}

#[test]
fn a_kill_at_any_point_leaves_every_world_and_of_each_pack_the_old_or_the_new_one() {
    let s = Setup::new("addon-kill");
    with_old_content(&s);
    let file = replacing_addon(&s);
    let mut seen = Vec::new();
    import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if !matches!(step, Step::Unpacking(_)) {
            seen.push(listed(&s));
        }
    })
    .unwrap();

    let old_b = "behavior_packs/mine Old B".to_owned();
    let new_b = format!("behavior_packs/{BEHAVIOR} New B");
    let old_r = format!("resource_packs/{RESOURCE} Old R");
    let new_r = format!("resource_packs/{RESOURCE} New R");
    let (old_w, new_w) = ("world Old World".to_owned(), "world New World".to_owned());
    assert_eq!(
        seen,
        [
            vec![old_b.clone(), old_r.clone(), old_w.clone()],
            vec![old_b.clone(), old_r, new_w.clone(), old_w.clone()],
            vec![old_b.clone(), new_r.clone(), new_w.clone(), old_w.clone()],
            vec![
                new_b.clone(),
                old_b,
                new_r.clone(),
                new_w.clone(),
                old_w.clone()
            ],
            vec![new_b, new_r, new_w, old_w],
        ]
    );
    s.assert_no_temp_folder();
}

fn numbered_uuid(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

/// Puts a pack in the profile's folder `packs`, as a folder `id` with only a manifest.
fn installed(s: &Setup, packs: &str, id: &str, name: &str, uuid: &str, module_type: &str) {
    let folder = game_folder(s, packs).join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manifest.json"),
        manifest(name, uuid, module_type),
    )
    .unwrap();
}

#[test]
fn each_manifest_in_a_pack_folder_is_read_once_however_many_packs_are_added() {
    let s = Setup::new("addon-reads");
    let resource_packs = game_folder(&s, "resource_packs");
    let behavior_packs = game_folder(&s, "behavior_packs");
    let mut wanted = Vec::new();
    for n in 0..20 {
        let id = format!("old-{n}");
        installed(
            &s,
            "resource_packs",
            &id,
            "Old",
            &numbered_uuid(n),
            "resources",
        );
        installed(&s, "behavior_packs", &id, "Old", &numbered_uuid(n), "data");
        wanted.push(resource_packs.join(&id));
        wanted.push(behavior_packs.join(&id));
    }
    // Half of these replace a pack.
    let packs: Vec<_> = (10..30)
        .map(|n| (format!("{n}/manifest.json"), numbered_uuid(n)))
        .map(|(entry, uuid)| (entry, manifest("New", &uuid, "resources"), uuid))
        .collect();
    let mut entries: Vec<(&str, &[u8])> = packs
        .iter()
        .map(|(entry, manifest, _)| (&**entry, &**manifest))
        .collect();
    let behavior = manifest("New", &numbered_uuid(0), "data");
    entries.push(("b/manifest.json", &behavior));
    let file = addon_file(&s, &entries);

    MANIFESTS_READ.take();
    import(&s.data, PROFILE, &file).unwrap();
    let mut read = MANIFESTS_READ.take();
    read.retain(|folder| folder.starts_with(s.profile_folder().join("games")));
    // The new packs are read once each as well, in place, for the names the import returns.
    wanted.extend(packs.iter().map(|(_, _, uuid)| resource_packs.join(uuid)));
    wanted.push(behavior_packs.join(numbered_uuid(0)));
    read.sort();
    wanted.sort();
    assert_eq!(read, wanted);

    assert_eq!(names(&resource_packs).len(), 30);
    assert_eq!(names(&behavior_packs).len(), 20);
    s.assert_no_temp_folder();
}

/// Each of two packs is in the folder named after the other's uuid, so the new packs meet each other's folders.
#[test]
fn packs_in_each_others_folders_are_each_replaced_and_never_missing() {
    let s = Setup::new("addon-crossed");
    installed(
        &s,
        "resource_packs",
        RESOURCE,
        "Old 2",
        BEHAVIOR,
        "resources",
    );
    installed(
        &s,
        "resource_packs",
        BEHAVIOR,
        "Old 1",
        RESOURCE,
        "resources",
    );
    let file = addon_file(
        &s,
        &[
            ("1.mcpack", &pack_zip("", "New 1", RESOURCE, "resources")),
            ("2.mcpack", &pack_zip("", "New 2", BEHAVIOR, "resources")),
        ],
    );
    let mut seen = Vec::new();
    import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if !matches!(step, Step::Unpacking(_)) {
            seen.push(listed(&s));
        }
    })
    .unwrap();
    let old_1 = format!("resource_packs/{BEHAVIOR} Old 1");
    let old_2 = format!("resource_packs/{RESOURCE} Old 2");
    let new_1 = format!("resource_packs/{RESOURCE}-2 New 1");
    let new_2 = format!("resource_packs/{BEHAVIOR} New 2");
    assert_eq!(
        seen,
        [
            vec![old_2.clone(), old_1.clone()],
            vec![old_2.clone(), new_1.clone(), old_1],
            vec![old_2.clone(), new_1.clone()],
            vec![old_2, new_1.clone(), new_2.clone()],
            vec![new_1, new_2],
        ]
    );
    s.assert_no_temp_folder();
}

/// What another import adds while this one waits for the folder is replaced too.
#[test]
fn the_packs_to_replace_are_looked_for_once_the_folder_is_locked() {
    let s = Setup::new("addon-late-pack");
    let packs = game_folder(&s, "resource_packs");
    fs::create_dir_all(&packs).unwrap();
    let file = addon_file(&s, &[("r.mcpack", &resource_pack("New"))]);
    let held = fs::File::open(&packs).unwrap();
    held.lock().unwrap();
    let (unpacked, wait_unpacked) = mpsc::channel();
    thread::scope(|scope| {
        let (s, file) = (&s, &file);
        scope.spawn(move || {
            import_with(&s.data, PROFILE, file, &Limits::default(), &mut |step| {
                if step == Step::Unpacked {
                    unpacked.send(()).unwrap();
                }
            })
            .unwrap();
        });
        wait_unpacked.recv().unwrap();
        // Long enough for the import to look, were it not to wait for the lock.
        thread::sleep(Duration::from_millis(200));
        installed(s, "resource_packs", "late", "Late", RESOURCE, "resources");
        held.unlock().unwrap();
    });
    assert_eq!(listed(&s), [format!("resource_packs/{RESOURCE} New")]);
    s.assert_no_temp_folder();
}

#[test]
fn an_error_at_the_last_item_moves_the_earlier_ones_back() {
    let s = Setup::new("addon-undo");
    with_old_content(&s);
    let before = game_files(&s);
    let file = replacing_addon(&s);
    // A folder cannot be moved to another parent without write permission on it, so the new behaviour pack goes in
    // and the old one cannot leave.
    let stuck = game_folder(&s, "behavior_packs").join("mine");
    set_mode(&stuck, 0o555);
    let mut moves = 0;
    let result = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        moves += u32::from(step == Step::Moved);
        let now = listed(&s);
        for pack in [" Old R", " Old B"] {
            let new = pack.replace("Old", "New");
            assert!(
                now.iter().any(|n| n.ends_with(pack) || n.ends_with(&new)),
                "{now:?}"
            );
        }
    });
    set_mode(&stuck, 0o755);
    let error = result.unwrap_err();
    assert!(matches!(error, ContentError::Write(_)), "{error:?}");
    // The world, the resource pack and the new behaviour pack, there and back.
    assert_eq!(moves, 6);
    assert_eq!(game_files(&s), before);
    s.assert_no_temp_folder();

    import(&s.data, PROFILE, &file).unwrap();
    assert_eq!(listed(&s).len(), 4);
}

#[test]
fn an_item_that_cannot_be_moved_back_stays_and_the_others_still_go() {
    let s = Setup::new("addon-stuck");
    with_old_content(&s);
    let file = replacing_addon(&s);
    let resource_packs = game_folder(&s, "resource_packs");
    let behavior_packs = game_folder(&s, "behavior_packs");
    let mut moves = 0;
    let result = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        moves += u32::from(step == Step::Moved);
        if step == Step::Moved && moves == 2 {
            set_mode(&resource_packs, 0o555);
            set_mode(&behavior_packs, 0o555);
        }
    });
    set_mode(&resource_packs, 0o755);
    set_mode(&behavior_packs, 0o755);
    let error = result.unwrap_err();
    assert!(matches!(error, ContentError::Write(_)), "{error:?}");
    assert_eq!(
        listed(&s),
        [
            "behavior_packs/mine Old B".to_owned(),
            format!("resource_packs/{RESOURCE} New R"),
            "world Old World".to_owned()
        ]
    );
    s.assert_no_temp_folder();
}

#[test]
fn a_linked_folder_for_one_item_stops_the_import_before_any_is_added() {
    let s = Setup::new("addon-linked");
    let target = s.data.join("target");
    fs::create_dir(&target).unwrap();
    let worlds = game_folder(&s, "minecraftWorlds");
    fs::create_dir_all(worlds.parent().unwrap()).unwrap();
    symlink(&target, &worlds).unwrap();
    let error = try_import(
        &s,
        &[
            ("a.mcpack", &resource_pack("R")),
            ("b.mcworld", &world_zip("", "World")),
        ],
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            ContentError::LinkedFolder {
                folder: "minecraftWorlds"
            }
        ),
        "{error:?}"
    );
    assert_eq!(names(&game_folder(&s, "resource_packs")), [""; 0]);
    assert_eq!(names(&target), [""; 0]);
    s.assert_no_temp_folder();
}

#[test]
fn a_game_that_starts_while_an_addon_is_unpacked_stops_the_import() {
    let s = Setup::new("addon-playing");
    with_old_content(&s);
    let before = game_files(&s);
    let file = replacing_addon(&s);
    let mut game = None;
    let error = import_with(&s.data, PROFILE, &file, &Limits::default(), &mut |step| {
        if step == Step::Unpacked {
            game = Some(FakeGame::start(&s.data, PROFILE));
        }
    })
    .unwrap_err();
    assert!(game.is_some());
    assert!(matches!(error, ContentError::Playing), "{error:?}");
    assert_eq!(game_files(&s), before);
    s.assert_no_temp_folder();
}

#[test]
fn imports_at_the_same_time_leave_one_whole_pack_of_each_kind() {
    let s = Setup::new("addon-at-once");
    with_old_content(&s);
    let (resource, behavior) = (resource_pack("R"), behavior_pack("B"));
    let one_way = zip(&[("1.mcpack", &resource), ("2.mcpack", &behavior)]);
    let other_way = zip(&[("1.mcpack", &behavior), ("2.mcpack", &resource)]);
    let files = [
        s.file("one-way.mcaddon", &one_way),
        s.file("other-way.mcaddon", &other_way),
        s.file("r.mcpack", &resource),
        s.file("b.mcpack", &behavior),
    ];
    thread::scope(|scope| {
        for file in &files {
            scope.spawn(|| {
                for _ in 0..5 {
                    import(&s.data, PROFILE, file).unwrap();
                }
            });
        }
    });
    assert_eq!(
        listed(&s),
        [
            format!("behavior_packs/{BEHAVIOR} B"),
            format!("resource_packs/{RESOURCE} R"),
            "world Old World".to_owned()
        ]
    );
    s.assert_no_temp_folder();
}
