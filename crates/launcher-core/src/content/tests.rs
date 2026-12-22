use std::cell::RefCell;
use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use super::*;
use crate::paths;
use crate::profiles::{self, PROFILES_FILE};

pub(super) const PROFILE: &str = "p2";

thread_local! {
    /// The pack folders [`read_manifest`] was given on this thread, in order.
    pub(super) static MANIFESTS_READ: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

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
pub(super) fn data_with_profiles(test: &str) -> PathBuf {
    let data = scratch(test);
    profiles::create(&data, "Survival", None).unwrap();
    data
}

pub(super) fn worlds_dir(data: &Path) -> PathBuf {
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
fn a_pack_uuid_is_listed_cleaned() {
    let data = data_with_profiles("pack-uuid-cleaned");
    for (id, uuid) in [("a", r"\u00a7a ab\tcd\u202e "), ("b", r" \u200b ")] {
        manifest_file(
            &pack_folder(&data, PackKind::ResourcePack, id),
            format!(r#"{{"header": {{"uuid": "{uuid}"}}}}"#),
        );
    }
    let listed = packs(&data, PROFILE).unwrap();
    let uuids: Vec<_> = listed.iter().map(Pack::uuid).collect();
    assert_eq!(uuids, [Some("abcd"), None]);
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

/// A baseline JPEG of one grey level, `blocks_wide` by `blocks_high` 8x8 blocks, built by hand so the tests need no
/// image library. Every coefficient but the first block's DC is zero, which two tiny Huffman tables encode.
fn solid_jpeg(blocks_wide: u16, blocks_high: u16, level: u8) -> Vec<u8> {
    let segment = |out: &mut Vec<u8>, marker: u8, body: &[u8]| {
        out.extend_from_slice(&[0xFF, marker]);
        out.extend_from_slice(&u16::try_from(body.len() + 2).unwrap().to_be_bytes());
        out.extend_from_slice(body);
    };
    let mut out = vec![0xFF, 0xD8];
    // Quantisation table 0: every step 1, so coefficients go into the file as computed.
    let mut dqt = vec![0x00];
    dqt.extend_from_slice(&[1; 64]);
    segment(&mut out, 0xDB, &dqt);
    let mut sof = vec![8];
    sof.extend_from_slice(&(blocks_high * 8).to_be_bytes());
    sof.extend_from_slice(&(blocks_wide * 8).to_be_bytes());
    sof.extend_from_slice(&[1, 1, 0x11, 0]);
    segment(&mut out, 0xC0, &sof);
    // A constant block's DC is 8 x (level - 128); its size category is the bit length of its magnitude.
    let dc = 8 * (i32::from(level) - 128);
    let category = u8::try_from(32 - dc.unsigned_abs().leading_zeros()).unwrap();
    // DC table 0: categories 0 and `category`, coded 00 and 01. AC table 0: end-of-block only, coded 0.
    let mut dht = vec![0x00, 0, 2];
    dht.extend_from_slice(&[0; 14]);
    dht.extend_from_slice(&[0, category]);
    dht.extend_from_slice(&[0x10, 1]);
    dht.extend_from_slice(&[0; 15]);
    dht.push(0x00);
    segment(&mut out, 0xC4, &dht);
    segment(&mut out, 0xDA, &[1, 1, 0x00, 0, 63, 0]);

    let mut bits: Vec<bool> = Vec::new();
    let mut push = |value: u32, len: u8| {
        for i in (0..len).rev() {
            bits.push(value >> i & 1 == 1);
        }
    };
    let extra = if dc < 0 {
        (dc - 1) as u32 & ((1 << category) - 1)
    } else {
        dc as u32
    };
    push(0b01, 2);
    push(extra, category);
    push(0, 1);
    for _ in 1..u32::from(blocks_wide) * u32::from(blocks_high) {
        push(0b00, 2);
        push(0, 1);
    }
    while !bits.len().is_multiple_of(8) {
        bits.push(true);
    }
    for byte in bits.chunks(8) {
        let byte = byte.iter().fold(0u8, |b, &bit| b << 1 | u8::from(bit));
        out.push(byte);
        if byte == 0xFF {
            out.push(0x00);
        }
    }
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

/// The first bytes of a PNG, enough for the format check.
const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

#[test]
fn a_world_icon_comes_back_with_its_bytes_and_format() {
    let data = data_with_profiles("icon-world");
    let jpeg = solid_jpeg(100, 56, 200);
    fs::write(world(&data, "w1").join(ICON_FILE), &jpeg).unwrap();
    let icon = icon(&data, PROFILE, ItemKind::World, "w1")
        .unwrap()
        .unwrap();
    assert_eq!(icon.format(), IconFormat::Jpeg);
    assert_eq!(icon.format().as_str(), "jpeg");
    assert_eq!(icon.bytes(), jpeg.as_slice());
    assert_eq!(icon.into_bytes(), jpeg);
}

#[test]
fn a_data_url_names_the_format_and_holds_the_bytes_as_padded_base64() {
    let jpeg = Icon {
        format: IconFormat::Jpeg,
        bytes: vec![0xFF, 0xD8, 0xFF, 0xFB],
    };
    assert_eq!(jpeg.data_url(), "data:image/jpeg;base64,/9j/+w==");
    let png = Icon {
        format: IconFormat::Png,
        bytes: PNG_SIGNATURE.to_vec(),
    };
    assert_eq!(png.data_url(), "data:image/png;base64,iVBORw0KGgo=");
}

#[test]
fn an_item_kind_is_parsed_from_its_json_name_only() {
    assert_eq!(ItemKind::parse("world"), Some(ItemKind::World));
    assert_eq!(ItemKind::World.as_str(), "world");
    for kind in [PackKind::ResourcePack, PackKind::BehaviorPack] {
        assert_eq!(ItemKind::parse(kind.as_str()), Some(kind.into()));
        assert_eq!(ItemKind::from(kind).as_str(), kind.as_str());
    }
    for text in [
        "",
        "World",
        "worlds",
        " world",
        "resource-pack",
        "skin_pack",
    ] {
        assert_eq!(ItemKind::parse(text), None, "{text:?}");
    }
}

#[test]
fn a_pack_icon_comes_back_from_its_own_kind_folder() {
    let data = data_with_profiles("icon-packs");
    fs::write(
        pack_folder(&data, PackKind::ResourcePack, "same").join(PACK_ICON_FILE),
        PNG_START,
    )
    .unwrap();
    pack_folder(&data, PackKind::BehaviorPack, "same");
    let resource = icon(&data, PROFILE, ItemKind::ResourcePack, "same").unwrap();
    assert_eq!(resource.map(|i| i.format()), Some(IconFormat::Png));
    assert_eq!(
        icon(&data, PROFILE, PackKind::BehaviorPack.into(), "same").unwrap(),
        None
    );
}

#[test]
fn the_format_comes_from_the_first_bytes_not_the_file_name() {
    let data = data_with_profiles("icon-sniff");
    fs::write(world(&data, "w1").join(ICON_FILE), PNG_START).unwrap();
    fs::write(
        pack_folder(&data, PackKind::BehaviorPack, "bp").join(PACK_ICON_FILE),
        solid_jpeg(1, 1, 30),
    )
    .unwrap();
    let world_icon = icon(&data, PROFILE, ItemKind::World, "w1")
        .unwrap()
        .unwrap();
    assert_eq!(world_icon.format(), IconFormat::Png);
    let pack_icon = icon(&data, PROFILE, ItemKind::BehaviorPack, "bp")
        .unwrap()
        .unwrap();
    assert_eq!(pack_icon.format(), IconFormat::Jpeg);
}

#[test]
fn an_icon_over_2_mib_is_refused_by_its_size() {
    let data = data_with_profiles("icon-size");
    for (id, len) in [("fits", ICON_READ_MAX), ("over", ICON_READ_MAX + 1)] {
        let path = world(&data, id).join(ICON_FILE);
        let mut start = solid_jpeg(1, 1, 128);
        start.truncate(4);
        fs::write(&path, start).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(len)
            .unwrap();
    }
    let fits = icon(&data, PROFILE, ItemKind::World, "fits")
        .unwrap()
        .unwrap();
    assert_eq!(fits.bytes().len() as u64, ICON_READ_MAX);
    assert_eq!(icon(&data, PROFILE, ItemKind::World, "over").unwrap(), None);
}

#[test]
fn a_missing_linked_odd_or_unrecognised_icon_is_none() {
    let data = data_with_profiles("icon-none");
    world(&data, "missing");
    fs::create_dir(world(&data, "folder").join(ICON_FILE)).unwrap();
    let target = data.join("elsewhere.jpeg");
    fs::write(&target, solid_jpeg(1, 1, 200)).unwrap();
    symlink(&target, world(&data, "linked").join(ICON_FILE)).unwrap();
    let fifo = world(&data, "fifo").join(ICON_FILE);
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    fs::write(world(&data, "empty").join(ICON_FILE), b"").unwrap();
    fs::write(world(&data, "gif").join(ICON_FILE), b"GIF89a\x01\0\x01\0").unwrap();
    fs::write(world(&data, "short").join(ICON_FILE), [0xFF, 0xD8]).unwrap();
    fs::write(world(&data, "png-cut").join(ICON_FILE), &PNG_START[..7]).unwrap();
    for id in [
        "missing", "folder", "linked", "fifo", "empty", "gif", "short", "png-cut",
    ] {
        assert_eq!(
            icon(&data, PROFILE, ItemKind::World, id).unwrap(),
            None,
            "{id}"
        );
    }
}

#[test]
fn an_id_that_is_not_a_listed_folder_of_its_kind_is_an_unknown_item() {
    let data = data_with_profiles("icon-ids");
    let real = world(&data, "w1");
    fs::write(real.join(ICON_FILE), solid_jpeg(1, 1, 200)).unwrap();
    world(&data, ".hidden");
    world(&data, "tab\there");
    fs::write(worlds_dir(&data).join("a-file"), b"").unwrap();
    symlink(&real, worlds_dir(&data).join("linked")).unwrap();
    pack_folder(&data, PackKind::ResourcePack, "rp");
    let bad = [
        "",
        ".",
        "..",
        "../minecraftWorlds/w1",
        "w1/",
        "w1/db",
        "/w1",
        ".hidden",
        "w1\0",
        "\0",
        "tab\there",
        "w9",
        "a-file",
        "linked",
        "rp",
    ];
    for id in bad {
        let error = icon(&data, PROFILE, ItemKind::World, id).unwrap_err();
        assert!(
            matches!(&error, ContentError::UnknownItem { kind: ItemKind::World, id: named } if named == id),
            "{id:?}: {error:?}"
        );
        assert!(
            !error.to_string().contains(&*data.to_string_lossy()),
            "{error}"
        );
    }
    let error = icon(&data, PROFILE, ItemKind::ResourcePack, "w1").unwrap_err();
    assert_eq!(error.to_string(), "no resource pack has the id \"w1\"");
    let error = icon(&data, PROFILE, ItemKind::BehaviorPack, "rp").unwrap_err();
    assert_eq!(error.to_string(), "no behavior pack has the id \"rp\"");
    assert_eq!(
        icon(&data, PROFILE, ItemKind::World, "w9")
            .unwrap_err()
            .to_string(),
        "no world has the id \"w9\""
    );
    assert!(
        icon(&data, PROFILE, ItemKind::World, "w1")
            .unwrap()
            .is_some()
    );
}

#[test]
fn item_folder_gives_the_folder_of_a_listed_id() {
    let data = data_with_profiles("item-folder");
    let real = world(&data, "AbCdEfGhIjk=");
    assert_eq!(
        item_folder(&data, PROFILE, ItemKind::World, "AbCdEfGhIjk=").unwrap(),
        real
    );
}

#[test]
fn an_item_of_a_profile_that_never_ran_is_unknown() {
    let data = data_with_profiles("icon-never-ran");
    let error = icon(&data, PROFILE, ItemKind::World, "w1").unwrap_err();
    assert!(
        matches!(error, ContentError::UnknownItem { .. }),
        "{error:?}"
    );
    assert!(!paths::profile_data_dir(&data, PROFILE).exists());
}

#[test]
fn an_icon_of_an_unknown_profile_is_an_unknown_profile() {
    let data = data_with_profiles("icon-unknown-profile");
    let error = icon(&data, "p9", ItemKind::World, "w1").unwrap_err();
    assert!(
        matches!(&error, ContentError::UnknownProfile { id } if id == "p9"),
        "{error:?}"
    );
}

#[test]
fn a_linked_folder_on_the_way_to_an_icon_is_an_error() {
    let data = data_with_profiles("icon-linked-folder");
    let real = data.join("real");
    fs::create_dir_all(real.join("rp")).unwrap();
    fs::write(real.join("rp").join(PACK_ICON_FILE), PNG_START).unwrap();
    let link = packs_dir(&data, PackKind::ResourcePack);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&real, &link).unwrap();
    let error = icon(&data, PROFILE, ItemKind::ResourcePack, "rp").unwrap_err();
    assert!(
        matches!(
            error,
            ContentError::LinkedFolder {
                folder: "resource_packs"
            }
        ),
        "{error:?}"
    );
}
