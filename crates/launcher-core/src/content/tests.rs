use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use super::*;
use crate::paths;
use crate::profiles::{self, PROFILES_FILE};

const PROFILE: &str = "p2";

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-content-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A data folder whose profiles file holds `p1` and `p2`, and no game data folder yet.
fn data_with_profiles(test: &str) -> PathBuf {
    let data = scratch(test);
    profiles::create(&data, "Survival", None).unwrap();
    data
}

fn worlds_dir(data: &Path) -> PathBuf {
    paths::profile_data_dir(data, PROFILE).join("games/com.mojang/minecraftWorlds")
}

/// An empty world folder `id` in `p2`'s worlds folder.
fn world(data: &Path, id: &str) -> PathBuf {
    let folder = worlds_dir(data).join(id);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn level_name(folder: &Path, bytes: impl AsRef<[u8]>) {
    fs::write(folder.join(LEVEL_NAME_FILE), bytes).unwrap();
}

/// Writes `level.dat` with its modification time `secs` after 1970.
fn played_at(folder: &Path, secs: u64) {
    let file = File::create(folder.join(LEVEL_DAT_FILE)).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

/// The name `p2`'s only world, `w1`, lists under once its `levelname.txt` holds `bytes`.
fn name_of(test: &str, bytes: impl AsRef<[u8]>) -> String {
    let data = data_with_profiles(test);
    level_name(&world(&data, "w1"), bytes);
    let listed = worlds(&data, PROFILE).unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    listed[0].name().to_owned()
}

fn ids(listed: &[World]) -> Vec<&str> {
    listed.iter().map(World::id).collect()
}

#[test]
fn worlds_come_from_the_profiles_minecraft_worlds_folder() {
    let data = data_with_profiles("layout");
    let first = world(&data, "AbCdEfGhIjk=");
    level_name(&first, "My World\n");
    played_at(&first, 1_797_843_900);
    fs::write(first.join(ICON_FILE), b"jpeg").unwrap();
    fs::create_dir(first.join("db")).unwrap();
    let second = world(&data, "w2");
    level_name(&second, "Second");

    let other = paths::profile_data_dir(&data, "p1").join("games/com.mojang/minecraftWorlds/w3");
    fs::create_dir_all(other).unwrap();

    let listed = worlds(&data, PROFILE).unwrap();
    assert_eq!(
        serde_json::to_value(&listed).unwrap(),
        serde_json::json!([
            {"id": "AbCdEfGhIjk=", "name": "My World", "last_played": 1_797_843_900, "has_icon": true},
            {"id": "w2", "name": "Second", "last_played": null, "has_icon": false},
        ])
    );
    assert_eq!(listed[0].last_played(), Some(1_797_843_900));
    assert!(listed[0].has_icon());
}

#[test]
fn worlds_are_newest_played_first_then_by_name() {
    let data = data_with_profiles("order");
    for (id, name, played) in [
        ("a", "Old", Some(100)),
        ("b", "Zebra", Some(300)),
        ("c", "Apple", Some(300)),
        ("d", "Never B", None),
        ("e", "Never A", None),
        ("f", "Middle", Some(200)),
    ] {
        let folder = world(&data, id);
        level_name(&folder, name);
        if let Some(secs) = played {
            played_at(&folder, secs);
        }
    }
    let listed = worlds(&data, PROFILE).unwrap();
    assert_eq!(ids(&listed), ["c", "b", "f", "a", "e", "d"]);
}

#[test]
fn a_profile_whose_folders_do_not_exist_yet_lists_nothing() {
    let data = data_with_profiles("missing");
    assert!(worlds(&data, PROFILE).unwrap().is_empty());
    let mut folder = paths::profile_data_dir(&data, PROFILE);
    for part in ["", "games", "com.mojang", "minecraftWorlds"] {
        folder.push(part);
        fs::create_dir_all(&folder).unwrap();
        assert!(worlds(&data, PROFILE).unwrap().is_empty(), "{part}");
    }
}

#[test]
fn an_unknown_profile_is_its_own_error() {
    let data = data_with_profiles("unknown");
    let error = worlds(&data, "p9").unwrap_err();
    assert!(
        matches!(&error, ContentError::UnknownProfile { id } if id == "p9"),
        "{error:?}"
    );
    assert_eq!(error.to_string(), "no profile has the id \"p9\"");
}

#[test]
fn a_data_folder_without_profiles_knows_no_profile_and_gains_no_profiles_file() {
    let data = scratch("no-profiles");
    let error = worlds(&data, "p1").unwrap_err();
    assert!(
        matches!(error, ContentError::UnknownProfile { .. }),
        "{error:?}"
    );
    assert!(!data.join(PROFILES_FILE).exists());
}

#[test]
fn a_profiles_file_bmac_cannot_read_is_a_profiles_error() {
    let data = scratch("bad-profiles");
    fs::write(data.join(PROFILES_FILE), b"not json").unwrap();
    let error = worlds(&data, PROFILE).unwrap_err();
    assert!(matches!(error, ContentError::Profiles(_)), "{error:?}");
}

#[test]
fn the_name_is_the_first_line_trimmed() {
    assert_eq!(
        name_of("first-line", "  My World \r\nsecond line\n"),
        "My World"
    );
}

#[test]
fn formatting_codes_are_removed_with_the_character_after_them() {
    assert_eq!(
        name_of("formatting", "§aGreen §lBold§r World§"),
        "Green Bold World"
    );
    assert_eq!(name_of("formatting-lead", "§c  Red"), "Red");
    assert_eq!(name_of("formatting-multibyte", "§éKept"), "Kept");
}

#[test]
fn control_characters_are_dropped() {
    assert_eq!(
        name_of("control", "My\tWor\u{7}ld\u{1b}[31m\u{85}"),
        "MyWorld[31m"
    );
}

#[test]
fn direction_overrides_separators_and_invisible_characters_are_dropped() {
    assert_eq!(
        name_of(
            "invisible",
            "\u{feff}My\u{202e}dlroW\u{202c} \u{2066}A\u{2069}\u{2028}B\u{2029}\u{200b}C\u{200f}"
        ),
        "MydlroW ABC"
    );
}

#[test]
fn zero_width_joiners_and_non_joiners_are_kept() {
    let name =
        "\u{1F468}\u{200D}\u{1F469} \u{645}\u{6cc}\u{200C}\u{62e}\u{648}\u{627}\u{647}\u{645}";
    assert_eq!(name_of("joiners", name), name);
}

#[test]
fn the_name_is_cut_to_100_characters() {
    let long = "é".repeat(150);
    assert_eq!(name_of("long", &long), "é".repeat(100));
}

#[test]
fn only_the_first_4_kib_are_read() {
    let mut bytes = vec![b' '; NAME_READ_MAX];
    bytes.extend_from_slice(b"Hidden\n");
    assert_eq!(name_of("past-limit", &bytes), "w1");
}

#[test]
fn a_character_cut_by_the_4_kib_limit_does_not_make_the_name_invalid() {
    let mut bytes = vec![b'a'; NAME_READ_MAX - 1];
    bytes.extend_from_slice("é".as_bytes());
    assert_eq!(name_of("split-char", &bytes), "a".repeat(100));
}

#[test]
fn the_folder_name_stands_in_for_a_missing_empty_or_unreadable_name() {
    let data = data_with_profiles("fallback");
    world(&data, "missing");
    level_name(&world(&data, "empty"), "");
    level_name(&world(&data, "blank"), "  \n Second line");
    level_name(&world(&data, "codes-only"), "§a§l");
    level_name(&world(&data, "not-utf8"), b"Bad \xff name");
    let folder = world(&data, "a-folder");
    fs::create_dir(folder.join(LEVEL_NAME_FILE)).unwrap();
    let listed = worlds(&data, PROFILE).unwrap();
    for world in &listed {
        assert_eq!(world.name(), world.id());
    }
    assert_eq!(listed.len(), 6);
}

#[test]
fn a_linked_level_name_is_not_followed() {
    let data = data_with_profiles("linked-name");
    let target = data.join("elsewhere.txt");
    fs::write(&target, "Secret").unwrap();
    symlink(&target, world(&data, "w1").join(LEVEL_NAME_FILE)).unwrap();
    assert_eq!(worlds(&data, PROFILE).unwrap()[0].name(), "w1");
}

#[test]
fn last_played_is_level_dats_modification_time_or_none() {
    let data = data_with_profiles("played");
    played_at(&world(&data, "played"), 1_709_210_040);
    world(&data, "never");
    let folder = world(&data, "linked");
    let target = data.join("level.dat");
    File::create(&target)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(5))
        .unwrap();
    symlink(&target, folder.join(LEVEL_DAT_FILE)).unwrap();
    let listed = worlds(&data, PROFILE).unwrap();
    let played: Vec<_> = listed.iter().map(|w| (w.id(), w.last_played())).collect();
    assert_eq!(
        played,
        [
            ("played", Some(1_709_210_040)),
            ("linked", None),
            ("never", None)
        ]
    );
}

#[test]
fn has_icon_is_whether_the_icon_is_a_regular_file() {
    let data = data_with_profiles("icon");
    fs::write(world(&data, "file").join(ICON_FILE), b"").unwrap();
    world(&data, "none");
    fs::create_dir(world(&data, "folder").join(ICON_FILE)).unwrap();
    let target = data.join("icon.jpeg");
    fs::write(&target, b"jpeg").unwrap();
    symlink(&target, world(&data, "link").join(ICON_FILE)).unwrap();
    let listed = worlds(&data, PROFILE).unwrap();
    let icons: Vec<_> = listed.iter().map(|w| (w.id(), w.has_icon())).collect();
    assert_eq!(
        icons,
        [
            ("file", true),
            ("folder", false),
            ("link", false),
            ("none", false)
        ]
    );
}

#[test]
fn hidden_entries_control_characters_files_and_links_are_skipped() {
    let data = data_with_profiles("skipped");
    let real = world(&data, "real");
    world(&data, ".hidden");
    world(&data, "tab\there");
    world(&data, "line\nbreak");
    fs::write(worlds_dir(&data).join("file"), b"").unwrap();
    symlink(&real, worlds_dir(&data).join("linked-world")).unwrap();
    let outside = data.join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, worlds_dir(&data).join("linked-outside")).unwrap();
    assert_eq!(ids(&worlds(&data, PROFILE).unwrap()), ["real"]);
}

#[test]
fn a_linked_folder_on_the_way_to_the_worlds_is_an_error() {
    let parts = [
        "profile-data",
        PROFILE,
        "games",
        "com.mojang",
        "minecraftWorlds",
    ];
    let labels = [
        "profile-data",
        "profile",
        "games",
        "com.mojang",
        "minecraftWorlds",
    ];
    for depth in 0..parts.len() {
        let data = data_with_profiles(&format!("linked-{depth}"));
        let real = data.join("real");
        let below: PathBuf = parts[depth + 1..].iter().collect();
        fs::create_dir_all(real.join(below).join("w1")).unwrap();
        let link: PathBuf = parts[..=depth].iter().collect();
        let link = data.join(link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&real, &link).unwrap();

        let error = worlds(&data, PROFILE).unwrap_err();
        assert!(
            matches!(error, ContentError::LinkedFolder { folder } if folder == labels[depth]),
            "{depth}: {error:?}"
        );
        assert!(!error.to_string().contains(&*data.to_string_lossy()));
    }
}

#[test]
fn utc_minute_prints_the_date_and_time_in_utc() {
    assert_eq!(utc_minute(0), "1970-01-01 00:00");
    assert_eq!(utc_minute(1_709_210_040), "2024-02-29 12:34");
    assert_eq!(utc_minute(1_797_843_900 + 59), "2026-12-21 09:05");
    assert_eq!(utc_minute(-60), "1969-12-31 23:59");
}

fn packs_dir(data: &Path, kind: PackKind) -> PathBuf {
    paths::profile_data_dir(data, PROFILE)
        .join("games/com.mojang")
        .join(kind.folder())
}

/// An empty pack folder `id` of `kind` in `p2`.
fn pack_folder(data: &Path, kind: PackKind, id: &str) -> PathBuf {
    let folder = packs_dir(data, kind).join(id);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn manifest_file(folder: &Path, bytes: impl AsRef<[u8]>) {
    fs::write(folder.join(MANIFEST_FILE), bytes).unwrap();
}

fn lang_file(folder: &Path, bytes: impl AsRef<[u8]>) {
    fs::create_dir_all(folder.join("texts")).unwrap();
    fs::write(folder.join(manifest::EN_US_LANG_FILE), bytes).unwrap();
}

/// The one pack `p2` lists once its only pack, the resource pack `rp`, holds `manifest`.
fn only_pack(test: &str, manifest: impl AsRef<[u8]>) -> Pack {
    let data = data_with_profiles(test);
    manifest_file(&pack_folder(&data, PackKind::ResourcePack, "rp"), manifest);
    let mut listed = packs(&data, PROFILE).unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    listed.remove(0)
}

fn pack_ids(listed: &[Pack]) -> Vec<&str> {
    listed.iter().map(Pack::id).collect()
}

#[test]
fn packs_come_from_the_resource_and_behavior_packs_folders_by_name() {
    let data = data_with_profiles("packs-layout");
    let rp = pack_folder(&data, PackKind::ResourcePack, "leaves");
    manifest_file(
        &rp,
        r#"{"header": {"name": "Better Leaves", "uuid": "r-uuid", "version": [1, 2, 0]}}"#,
    );
    fs::write(rp.join(PACK_ICON_FILE), b"png").unwrap();
    let bp = pack_folder(&data, PackKind::BehaviorPack, "mobs");
    manifest_file(
        &bp,
        r#"{"header": {"name": "Angry Mobs", "uuid": "b-uuid", "version": "0.3.1"}}"#,
    );
    let both = pack_folder(&data, PackKind::BehaviorPack, "leaves");
    manifest_file(&both, r#"{"header": {"name": "Better Leaves"}}"#);
    let other = paths::profile_data_dir(&data, "p1").join("games/com.mojang/resource_packs/x");
    fs::create_dir_all(other).unwrap();

    let listed = packs(&data, PROFILE).unwrap();
    assert_eq!(
        serde_json::to_value(&listed).unwrap(),
        serde_json::json!([
            {"kind": "behavior_pack", "id": "mobs", "name": "Angry Mobs", "uuid": "b-uuid", "version": "0.3.1",
             "has_icon": false},
            {"kind": "resource_pack", "id": "leaves", "name": "Better Leaves", "uuid": "r-uuid", "version": "1.2.0",
             "has_icon": true},
            {"kind": "behavior_pack", "id": "leaves", "name": "Better Leaves", "uuid": null, "version": null,
             "has_icon": false},
        ])
    );
    assert_eq!(listed[1].kind(), PackKind::ResourcePack);
    assert_eq!(listed[1].kind().as_str(), "resource_pack");
    assert_eq!(listed[1].uuid(), Some("r-uuid"));
    assert_eq!(listed[1].version(), Some("1.2.0"));
    assert!(listed[1].has_icon());
}

#[test]
fn a_profile_without_pack_folders_lists_no_packs() {
    let data = data_with_profiles("packs-missing");
    assert!(packs(&data, PROFILE).unwrap().is_empty());
    fs::create_dir_all(packs_dir(&data, PackKind::BehaviorPack)).unwrap();
    pack_folder(&data, PackKind::BehaviorPack, "only");
    assert_eq!(pack_ids(&packs(&data, PROFILE).unwrap()), ["only"]);
}

#[test]
fn packs_of_an_unknown_profile_is_its_own_error() {
    let data = data_with_profiles("packs-unknown");
    let error = packs(&data, "p9").unwrap_err();
    assert!(
        matches!(&error, ContentError::UnknownProfile { id } if id == "p9"),
        "{error:?}"
    );
}

#[test]
fn a_pack_without_a_readable_manifest_lists_under_its_folder_name() {
    let data = data_with_profiles("packs-no-manifest");
    pack_folder(&data, PackKind::ResourcePack, "missing");
    manifest_file(
        &pack_folder(&data, PackKind::ResourcePack, "broken"),
        "{\"header\": {\"name\": \"Half",
    );
    manifest_file(
        &pack_folder(&data, PackKind::ResourcePack, "no-name"),
        r#"{"header": {"uuid": "u1", "version": [2, 0, 0]}}"#,
    );
    fs::create_dir(pack_folder(&data, PackKind::BehaviorPack, "a-folder").join(MANIFEST_FILE))
        .unwrap();
    let target = data.join("manifest.json");
    fs::write(&target, r#"{"header": {"name": "Secret", "uuid": "s"}}"#).unwrap();
    symlink(
        &target,
        pack_folder(&data, PackKind::BehaviorPack, "linked").join(MANIFEST_FILE),
    )
    .unwrap();

    let listed = packs(&data, PROFILE).unwrap();
    let seen: Vec<_> = listed
        .iter()
        .map(|p| (p.id(), p.name(), p.uuid(), p.version()))
        .collect();
    assert_eq!(
        seen,
        [
            ("a-folder", "a-folder", None, None),
            ("broken", "broken", None, None),
            ("linked", "linked", None, None),
            ("missing", "missing", None, None),
            ("no-name", "no-name", Some("u1"), Some("2.0.0")),
        ]
    );
}

#[test]
fn a_manifest_with_comments_is_read() {
    let pack = only_pack(
        "packs-comments",
        "{\n  // by hand\n  \"header\": { /* shown */ \"name\": \"Commented\", \"version\": [1, 0, 0] }\n}\n",
    );
    assert_eq!(pack.name(), "Commented");
    assert_eq!(pack.version(), Some("1.0.0"));
}

#[test]
fn only_the_first_mib_of_a_manifest_is_read() {
    let manifest = br#"{"header": {"name": "Big"}}"#;
    let mut fits = vec![b' '; MANIFEST_READ_MAX - manifest.len()];
    fits.extend_from_slice(manifest);
    assert_eq!(only_pack("packs-mib-fits", &fits).name(), "Big");
    let mut past = vec![b' '; MANIFEST_READ_MAX];
    past.extend_from_slice(manifest);
    assert_eq!(only_pack("packs-mib-past", &past).name(), "rp");
}

#[test]
fn a_pack_name_is_cleaned_as_a_world_name_is() {
    let pack = only_pack(
        "packs-clean",
        r#"{"header": {"name": "  \u00a7aGreen\u202e Pack\u0007 "}}"#,
    );
    assert_eq!(pack.name(), "Green Pack");
    assert_eq!(
        only_pack("packs-clean-empty", r#"{"header": {"name": "\u00a7l "}}"#).name(),
        "rp"
    );
    let long = format!(r#"{{"header": {{"name": "{}"}}}}"#, "é".repeat(150));
    assert_eq!(only_pack("packs-clean-long", long).name(), "é".repeat(100));
}

#[test]
fn a_name_that_is_a_key_is_looked_up_in_en_us_lang() {
    let data = data_with_profiles("packs-lang");
    let keyed = pack_folder(&data, PackKind::ResourcePack, "keyed");
    manifest_file(&keyed, r#"{"header": {"name": "pack.name"}}"#);
    lang_file(
        &keyed,
        "## Comment\npack.description=Leaves, but better\npack.name=\u{a7}2Better Leaves\t#\tthe name\n",
    );
    let unlisted = pack_folder(&data, PackKind::ResourcePack, "unlisted");
    manifest_file(&unlisted, r#"{"header": {"name": "pack.name"}}"#);
    lang_file(&unlisted, "other=Value\n");
    let no_lang = pack_folder(&data, PackKind::BehaviorPack, "no-lang");
    manifest_file(&no_lang, r#"{"header": {"name": "pack.name"}}"#);
    let linked = pack_folder(&data, PackKind::BehaviorPack, "linked");
    manifest_file(&linked, r#"{"header": {"name": "pack.name"}}"#);
    let target = data.join("en_US.lang");
    fs::write(&target, "pack.name=Secret\n").unwrap();
    fs::create_dir(linked.join("texts")).unwrap();
    symlink(&target, linked.join(manifest::EN_US_LANG_FILE)).unwrap();

    let listed = packs(&data, PROFILE).unwrap();
    let names: Vec<_> = listed.iter().map(|p| (p.id(), p.name())).collect();
    assert_eq!(
        names,
        [
            ("keyed", "Better Leaves"),
            ("unlisted", "pack.name"),
            ("linked", "pack.name"),
            ("no-lang", "pack.name"),
        ]
    );
}

#[test]
fn only_the_first_256_kib_of_en_us_lang_are_read() {
    let data = data_with_profiles("packs-lang-limit");
    let filler = format!("pad={}\n", "x".repeat(1000));
    let mut early = filler.repeat(200);
    early.push_str("pack.name=Early\n");
    let mut late = filler.repeat(300);
    late.push_str("pack.name=Late\n");
    // The read stops inside this line, so its value would show cut short if a part line were taken as whole.
    let mut split = "x".repeat(LANG_READ_MAX - "pack.name=Sp".len());
    split.insert(0, '\n');
    split.truncate(LANG_READ_MAX - "pack.name=Sp".len());
    split.push_str("pack.name=Split Name\n");
    for (id, lang) in [("early", early), ("late", late), ("split", split)] {
        let folder = pack_folder(&data, PackKind::ResourcePack, id);
        manifest_file(&folder, r#"{"header": {"name": "pack.name"}}"#);
        lang_file(&folder, lang);
    }
    let listed = packs(&data, PROFILE).unwrap();
    let names: Vec<_> = listed.iter().map(|p| (p.id(), p.name())).collect();
    assert_eq!(
        names,
        [
            ("early", "Early"),
            ("late", "pack.name"),
            ("split", "pack.name"),
        ]
    );
}

#[test]
fn a_pack_has_an_icon_when_pack_icon_png_is_a_regular_file() {
    let data = data_with_profiles("packs-icon");
    fs::write(
        pack_folder(&data, PackKind::ResourcePack, "file").join(PACK_ICON_FILE),
        b"",
    )
    .unwrap();
    pack_folder(&data, PackKind::ResourcePack, "none");
    fs::create_dir(pack_folder(&data, PackKind::ResourcePack, "folder").join(PACK_ICON_FILE))
        .unwrap();
    let target = data.join("icon.png");
    fs::write(&target, b"png").unwrap();
    symlink(
        &target,
        pack_folder(&data, PackKind::ResourcePack, "link").join(PACK_ICON_FILE),
    )
    .unwrap();
    let listed = packs(&data, PROFILE).unwrap();
    let icons: Vec<_> = listed.iter().map(|p| (p.id(), p.has_icon())).collect();
    assert_eq!(
        icons,
        [
            ("file", true),
            ("folder", false),
            ("link", false),
            ("none", false)
        ]
    );
}

#[test]
fn hidden_entries_control_characters_files_and_links_are_not_packs() {
    let data = data_with_profiles("packs-skipped");
    for kind in [PackKind::ResourcePack, PackKind::BehaviorPack] {
        let real = pack_folder(&data, kind, "real");
        pack_folder(&data, kind, ".hidden");
        pack_folder(&data, kind, "tab\there");
        fs::write(packs_dir(&data, kind).join("pack.mcpack"), b"zip").unwrap();
        symlink(&real, packs_dir(&data, kind).join("linked")).unwrap();
    }
    assert_eq!(pack_ids(&packs(&data, PROFILE).unwrap()), ["real", "real"]);
}

#[test]
fn a_linked_pack_kind_folder_is_an_error() {
    for kind in [PackKind::ResourcePack, PackKind::BehaviorPack] {
        let data = data_with_profiles(&format!("packs-linked-{}", kind.folder()));
        let real = data.join("real");
        fs::create_dir_all(real.join("p1")).unwrap();
        let link = packs_dir(&data, kind);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&real, &link).unwrap();
        let error = packs(&data, PROFILE).unwrap_err();
        assert!(
            matches!(error, ContentError::LinkedFolder { folder } if folder == kind.folder()),
            "{error:?}"
        );
        assert!(!error.to_string().contains(&*data.to_string_lossy()));
        assert!(error.to_string().contains("symbolic link"), "{error}");
    }
}

#[test]
fn a_linked_game_data_folder_is_an_error_for_packs_too() {
    let data = data_with_profiles("packs-linked-mojang");
    let real = data.join("real");
    fs::create_dir_all(real.join("resource_packs/p1")).unwrap();
    let link = paths::profile_data_dir(&data, PROFILE).join("games/com.mojang");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&real, &link).unwrap();
    let error = packs(&data, PROFILE).unwrap_err();
    assert!(
        matches!(
            error,
            ContentError::LinkedFolder {
                folder: "com.mojang"
            }
        ),
        "{error:?}"
    );
}
