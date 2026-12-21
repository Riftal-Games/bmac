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
