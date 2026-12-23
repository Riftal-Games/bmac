//! Runs `bmac content ...` with `BMAC_DATA_DIR` pointing at a temp folder.
//!
//! Debug builds only: a release binary ignores the data folder override and would read the real folder.
#![cfg(debug_assertions)]

use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use launcher_core::content::fixture;
use launcher_core::paths;
use launcher_core::profiles;

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-cli-content-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A data folder with profiles `p1` and `p2`.
fn data_with_profiles(test: &str) -> PathBuf {
    let data = scratch(test);
    profiles::create(&data, "Survival", None).unwrap();
    data
}

fn worlds_dir(data: &Path) -> PathBuf {
    paths::profile_data_dir(data, "p2").join("games/com.mojang/minecraftWorlds")
}

/// A world folder `id` in `p2` named `name`, saved `played` seconds after 1970, with an icon when `icon`.
fn world(data: &Path, id: &str, name: &str, played: Option<u64>, icon: bool) {
    let folder = worlds_dir(data).join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("levelname.txt"), name).unwrap();
    if let Some(secs) = played {
        File::create(folder.join("level.dat"))
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }
    if icon {
        fs::write(folder.join("world_icon.jpeg"), b"jpeg").unwrap();
    }
}

fn bmac(data_dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(args)
        .env(paths::DATA_DIR_ENV, data_dir)
        .output()
        .expect("run bmac")
}

/// Runs `args`, checks it succeeds, and returns its stdout after checking no path is in it.
fn ok(data_dir: &Path, args: &[&str]) -> String {
    let output = bmac(data_dir, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(!stdout.contains(&*data_dir.to_string_lossy()), "{stdout}");
    assert!(!stdout.contains("minecraftWorlds"), "{stdout}");
    assert!(!stdout.contains("com.mojang"), "{stdout}");
    stdout
}

/// Runs `args`, checks it fails with nothing on stdout, and returns its stderr after checking no path is in it.
fn fails(data_dir: &Path, args: &[&str]) -> String {
    let output = bmac(data_dir, args);
    assert!(!output.status.success(), "{args:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains(&*data_dir.to_string_lossy()), "{stderr}");
    stderr
}

fn three_worlds(test: &str) -> PathBuf {
    let data = data_with_profiles(test);
    world(
        &data,
        "AbCdEfGhIjk=",
        "§aMy World",
        Some(1_797_843_900),
        true,
    );
    world(&data, "w2", "Older", Some(1_709_210_040), false);
    world(&data, "w3", "Fresh", None, false);
    data
}

#[test]
fn worlds_prints_one_line_per_world_newest_played_first() {
    let data = three_worlds("lines");
    assert_eq!(
        ok(&data, &["content", "worlds", "p2"]),
        "AbCdEfGhIjk=\tMy World\t2026-12-21 09:05\n\
         w2\tOlder\t2024-02-29 12:34\n\
         w3\tFresh\t-\n"
    );
}

#[test]
fn worlds_json_prints_the_four_fields() {
    let data = three_worlds("json");
    assert_eq!(
        ok(&data, &["content", "worlds", "p2", "--json"]),
        "[{\"id\":\"AbCdEfGhIjk=\",\"name\":\"My World\",\"last_played\":1797843900,\"has_icon\":true},\
         {\"id\":\"w2\",\"name\":\"Older\",\"last_played\":1709210040,\"has_icon\":false},\
         {\"id\":\"w3\",\"name\":\"Fresh\",\"last_played\":null,\"has_icon\":false}]\n"
    );
}

#[test]
fn a_profile_that_never_ran_prints_nothing() {
    let data = data_with_profiles("empty");
    assert_eq!(ok(&data, &["content", "worlds", "p1"]), "");
    assert_eq!(ok(&data, &["content", "worlds", "p1", "--json"]), "[]\n");
}

#[test]
fn an_unknown_profile_exits_non_zero_and_says_why() {
    let data = data_with_profiles("unknown");
    assert_eq!(
        fails(&data, &["content", "worlds", "p9"]),
        "bmac: no profile has the id \"p9\"\n"
    );
}

#[test]
fn a_linked_worlds_folder_exits_non_zero_without_its_path() {
    let data = data_with_profiles("linked");
    let real = data.join("real");
    fs::create_dir_all(real.join("w1")).unwrap();
    let link = worlds_dir(&data);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&real, &link).unwrap();
    let stderr = fails(&data, &["content", "worlds", "p2", "--json"]);
    assert!(stderr.contains("symbolic link"), "{stderr}");
}

/// A pack folder `id` in `p2`'s `kind_folder` holding `manifest` as its `manifest.json`, when given.
fn pack(data: &Path, kind_folder: &str, id: &str, manifest: Option<&str>) -> PathBuf {
    let folder = paths::profile_data_dir(data, "p2")
        .join("games/com.mojang")
        .join(kind_folder)
        .join(id);
    fs::create_dir_all(&folder).unwrap();
    if let Some(manifest) = manifest {
        fs::write(folder.join("manifest.json"), manifest).unwrap();
    }
    folder
}

fn three_packs(test: &str) -> PathBuf {
    let data = data_with_profiles(test);
    let leaves = pack(
        &data,
        "resource_packs",
        "leaves",
        Some(r#"{"header": {"name": "pack.name", "uuid": "r-uuid", "version": [1, 2, 0]}}"#),
    );
    fs::create_dir(leaves.join("texts")).unwrap();
    fs::write(
        leaves.join("texts/en_US.lang"),
        "pack.name=Better Leaves\t#\tname\n",
    )
    .unwrap();
    fs::write(leaves.join("pack_icon.png"), b"png").unwrap();
    pack(
        &data,
        "behavior_packs",
        "mobs",
        Some(
            "// by hand\n{\"header\": {\"name\": \"\u{a7}cAngry Mobs\", \"uuid\": \"b-uuid\", \"version\": \"0.3.1\"}}",
        ),
    );
    pack(&data, "behavior_packs", "zz-unnamed", None);
    data
}

#[test]
fn packs_prints_one_line_per_pack_by_name() {
    let data = three_packs("packs-lines");
    assert_eq!(
        ok(&data, &["content", "packs", "p2"]),
        "behavior_pack\tmobs\tAngry Mobs\t0.3.1\n\
         resource_pack\tleaves\tBetter Leaves\t1.2.0\n\
         behavior_pack\tzz-unnamed\tzz-unnamed\t-\n"
    );
}

#[test]
fn packs_json_prints_the_six_fields() {
    let data = three_packs("packs-json");
    assert_eq!(
        ok(&data, &["content", "packs", "p2", "--json"]),
        "[{\"kind\":\"behavior_pack\",\"id\":\"mobs\",\"name\":\"Angry Mobs\",\"uuid\":\"b-uuid\",\
         \"version\":\"0.3.1\",\"has_icon\":false},\
         {\"kind\":\"resource_pack\",\"id\":\"leaves\",\"name\":\"Better Leaves\",\"uuid\":\"r-uuid\",\
         \"version\":\"1.2.0\",\"has_icon\":true},\
         {\"kind\":\"behavior_pack\",\"id\":\"zz-unnamed\",\"name\":\"zz-unnamed\",\"uuid\":null,\
         \"version\":null,\"has_icon\":false}]\n"
    );
}

#[test]
fn a_profile_that_never_ran_prints_no_packs() {
    let data = data_with_profiles("packs-empty");
    assert_eq!(ok(&data, &["content", "packs", "p1"]), "");
    assert_eq!(ok(&data, &["content", "packs", "p1", "--json"]), "[]\n");
}

#[test]
fn packs_of_an_unknown_profile_exits_non_zero_and_says_why() {
    let data = data_with_profiles("packs-unknown");
    assert_eq!(
        fails(&data, &["content", "packs", "p9", "--json"]),
        "bmac: no profile has the id \"p9\"\n"
    );
}

#[test]
fn a_linked_packs_folder_exits_non_zero_without_its_path() {
    let data = data_with_profiles("packs-linked");
    let real = data.join("real");
    fs::create_dir_all(real.join("p1")).unwrap();
    let link = paths::profile_data_dir(&data, "p2").join("games/com.mojang/behavior_packs");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&real, &link).unwrap();
    let stderr = fails(&data, &["content", "packs", "p2"]);
    assert_eq!(
        stderr,
        "bmac: the behavior_packs folder in the profile's game data is a symbolic link; bmac does not follow it\n"
    );
}

/// The start of a JPEG file, as the game writes a world icon.
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF\0";

/// The start of a PNG file.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

#[test]
fn icon_writes_a_worlds_icon_and_prints_its_format() {
    let data = three_worlds("icon-world");
    fs::write(worlds_dir(&data).join("w2/world_icon.jpeg"), JPEG).unwrap();
    let out = data.join("out.jpeg");
    let out_arg = out.to_str().unwrap();
    assert_eq!(
        ok(
            &data,
            &["content", "icon", "p2", "world", "w2", "--out", out_arg]
        ),
        "jpeg\n"
    );
    assert_eq!(fs::read(&out).unwrap(), JPEG);
}

#[test]
fn icon_reads_resource_and_behavior_pack_icons_by_their_bytes() {
    let data = three_packs("icon-packs");
    fs::write(
        pack(&data, "resource_packs", "leaves", None).join("pack_icon.png"),
        PNG,
    )
    .unwrap();
    fs::write(
        pack(&data, "behavior_packs", "mobs", None).join("pack_icon.png"),
        JPEG,
    )
    .unwrap();
    let out = data.join("icon");
    let out_arg = out.to_str().unwrap();
    assert_eq!(
        ok(
            &data,
            &[
                "content",
                "icon",
                "p2",
                "resource-pack",
                "leaves",
                "--out",
                out_arg
            ]
        ),
        "png\n"
    );
    assert_eq!(fs::read(&out).unwrap(), PNG);
    assert_eq!(
        ok(
            &data,
            &[
                "content",
                "icon",
                "p2",
                "behavior-pack",
                "mobs",
                "--out",
                out_arg
            ]
        ),
        "jpeg\n"
    );
    assert_eq!(fs::read(&out).unwrap(), JPEG);
}

#[test]
fn no_icon_prints_no_icon_exits_zero_and_writes_nothing() {
    let data = three_worlds("icon-none");
    let out = data.join("out");
    let out_arg = out.to_str().unwrap();
    // w3 has no icon file, and AbCdEfGhIjk='s holds bytes that are neither a JPEG nor a PNG.
    for id in ["w3", "AbCdEfGhIjk="] {
        assert_eq!(
            ok(
                &data,
                &["content", "icon", "p2", "world", id, "--out", out_arg]
            ),
            "no icon\n"
        );
        assert!(!out.exists());
    }
    fs::write(&out, b"kept").unwrap();
    assert_eq!(
        ok(
            &data,
            &["content", "icon", "p2", "world", "w3", "--out", out_arg]
        ),
        "no icon\n"
    );
    assert_eq!(fs::read(&out).unwrap(), b"kept");
}

#[test]
fn icon_of_an_unknown_item_exits_non_zero_and_says_why() {
    let data = three_worlds("icon-unknown");
    pack(&data, "resource_packs", "rp", None);
    let out = data.join("out");
    let out_arg = out.to_str().unwrap();
    for (kind, id, said) in [
        ("world", "w9", "no world has the id \"w9\""),
        ("world", "../w2", "no world has the id \"../w2\""),
        ("world", "..", "no world has the id \"..\""),
        ("world", "", "no world has the id \"\""),
        ("world", "rp", "no world has the id \"rp\""),
        ("behavior-pack", "rp", "no behavior pack has the id \"rp\""),
        ("resource-pack", "w2", "no resource pack has the id \"w2\""),
    ] {
        assert_eq!(
            fails(
                &data,
                &["content", "icon", "p2", kind, id, "--out", out_arg]
            ),
            format!("bmac: {said}\n")
        );
    }
    assert_eq!(
        fails(
            &data,
            &["content", "icon", "p9", "world", "w2", "--out", out_arg]
        ),
        "bmac: no profile has the id \"p9\"\n"
    );
    assert!(!out.exists());
}

#[test]
fn icon_needs_a_known_kind_and_an_out_file() {
    let data = three_worlds("icon-args");
    fails(
        &data,
        &["content", "icon", "p2", "skin", "w2", "--out", "x"],
    );
    fails(&data, &["content", "icon", "p2", "world", "w2"]);
}

/// Writes `bytes` to `name` in the data folder and returns the path as an argument.
fn picked(data: &Path, name: &str, bytes: &[u8]) -> String {
    let file = data.join(name);
    fs::write(&file, bytes).unwrap();
    file.into_os_string().into_string().unwrap()
}

/// The names in `p2`'s worlds folder, none when it does not exist.
fn world_folders(data: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(worlds_dir(data)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn import_adds_a_world_and_prints_its_kind_id_and_name() {
    let data = data_with_profiles("import");
    let file = picked(
        &data,
        "a.mcworld",
        &fixture::world_zip("Folder/", "§aMy World\n"),
    );
    let stdout = ok(&data, &["content", "import", "p2", &file]);
    let columns: Vec<&str> = stdout.strip_suffix('\n').unwrap().split('\t').collect();
    let [kind, id, name] = columns[..] else {
        panic!("{stdout:?}");
    };
    assert_eq!((kind, name), ("world", "My World"));
    assert_eq!(world_folders(&data), [id]);
    let listed = ok(&data, &["content", "worlds", "p2"]);
    assert!(listed.starts_with(&format!("{id}\tMy World\t")), "{listed}");
}

#[test]
fn a_refused_import_says_why_and_leaves_the_worlds_as_they_were() {
    let data = three_worlds("import-refused");
    let before = world_folders(&data);
    let world = fixture::world_zip("", "A");
    let not_content = "bmac: the file is not a complete Minecraft world (.mcworld), pack (.mcpack) or add-on (.mcaddon)\n";
    for (name, bytes, said) in [
        ("text.mcworld", &b"not a zip"[..], not_content),
        ("a.zip", &world, not_content),
        (
            "empty.mcworld",
            &fixture::zip(&[("levelname.txt", b"A")]),
            not_content,
        ),
    ] {
        let file = picked(&data, name, bytes);
        let args = ["content", "import", "p2", &file];
        assert_eq!(bmac(&data, &args).status.code(), Some(1), "{name}");
        assert_eq!(fails(&data, &args), said, "{name}");
    }
    let gone = data.join("gone.mcworld");
    let stderr = fails(&data, &["content", "import", "p2", gone.to_str().unwrap()]);
    assert!(
        stderr.starts_with("bmac: could not open the file: "),
        "{stderr}"
    );
    let file = picked(&data, "a.mcworld", &world);
    assert_eq!(
        fails(&data, &["content", "import", "p9", &file]),
        "bmac: no profile has the id \"p9\"\n"
    );
    assert_eq!(world_folders(&data), before);
}

#[test]
fn import_is_refused_while_the_profiles_own_game_runs() {
    let data = three_worlds("import-playing");
    let before = world_folders(&data);
    let file = picked(&data, "a.mcworld", &fixture::world_zip("", "A"));
    let game = fixture::FakeGame::start(&data, "p2");
    let args = ["content", "import", "p2", &file];
    assert_eq!(bmac(&data, &args).status.code(), Some(1));
    assert_eq!(
        fails(&data, &args),
        "bmac: the profile's game is running; \"bmac stop\" stops it\n"
    );
    assert_eq!(world_folders(&data), before);
    ok(&data, &["content", "import", "p1", &file]);

    drop(game);
    ok(&data, &args);
    assert_eq!(world_folders(&data).len(), before.len() + 1);
}

const RESOURCE_UUID: &str = "0c9a6e2c-3f5b-4c8e-9d1a-2b3c4d5e6f70";
const BEHAVIOR_UUID: &str = "1d0b7f3d-406c-4d9f-8e2b-3c4d5e6f7081";

/// The test holds the lock on the profiles, where an import stops before it makes a folder, and takes the profile off the
/// list as a delete does.
#[test]
fn an_import_whose_profile_was_deleted_meanwhile_exits_non_zero_and_leaves_no_folder() {
    let data = data_with_profiles("import-deleted");
    let file = picked(&data, "a.mcworld", &fixture::world_zip("", "A"));
    let profile = paths::profile_data_dir(&data, "p2");
    let leftover = profile.join(".import-0");
    fs::create_dir_all(&leftover).unwrap();
    let lock = File::open(&data).unwrap();
    lock.lock().unwrap();
    let importing = Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(["content", "import", "p2", &file])
        .env(paths::DATA_DIR_ENV, &data)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run bmac");
    // The import removes it once it has found the profile.
    let deadline = Instant::now() + Duration::from_secs(10);
    while leftover.exists() {
        assert!(Instant::now() < deadline, "the import did not begin");
        thread::sleep(Duration::from_millis(5));
    }
    let list = data.join(profiles::PROFILES_FILE);
    let mut store: serde_json::Value = serde_json::from_slice(&fs::read(&list).unwrap()).unwrap();
    store["profiles"].as_array_mut().unwrap().pop();
    let temp = data.join("new-profiles");
    fs::write(&temp, store.to_string()).unwrap();
    fs::rename(&temp, &list).unwrap();
    drop(lock);

    let output = importing.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "bmac: no profile has the id \"p2\"\n"
    );
    assert!(!profile.exists());
}

#[test]
fn import_adds_a_resource_pack_and_a_behavior_pack() {
    let data = data_with_profiles("import-packs");
    let resource = picked(
        &data,
        "r.mcpack",
        &fixture::pack_zip("", "Leaves", RESOURCE_UUID, "resources"),
    );
    let behavior = picked(
        &data,
        "b.mcpack",
        &fixture::pack_zip("Mobs/", "fixture.key", BEHAVIOR_UUID, "data"),
    );
    let resource_line = format!("resource_pack\t{RESOURCE_UUID}\tLeaves");
    let behavior_line = format!("behavior_pack\t{BEHAVIOR_UUID}\tFixture");
    // The second round replaces what the first added.
    for _ in 0..2 {
        assert_eq!(
            ok(&data, &["content", "import", "p2", &resource]),
            format!("{resource_line}\n")
        );
        assert_eq!(
            ok(&data, &["content", "import", "p2", &behavior]),
            format!("{behavior_line}\n")
        );
        assert_eq!(
            ok(&data, &["content", "packs", "p2"]),
            format!("{behavior_line}\t1.0.0\n{resource_line}\t1.0.0\n")
        );
    }
}

#[test]
fn import_adds_every_pack_in_an_addon_or_none() {
    let data = data_with_profiles("import-addon");
    let behavior = fixture::pack_zip("", "Mobs", BEHAVIOR_UUID, "data");
    let resource = fixture::pack_zip("", "Leaves", RESOURCE_UUID, "resources");
    let skins = fixture::pack_zip("", "Skins", RESOURCE_UUID, "skin_pack");
    let bad = picked(
        &data,
        "bad.mcaddon",
        &fixture::zip(&[("b.mcpack", &behavior), ("s.mcpack", &skins)]),
    );
    let args = ["content", "import", "p2", &bad];
    assert_eq!(bmac(&data, &args).status.code(), Some(1));
    assert_eq!(
        fails(&data, &args),
        "bmac: the pack is neither a resource pack nor a behavior pack, the only kinds bmac imports\n"
    );
    assert_eq!(ok(&data, &["content", "packs", "p2"]), "");

    let good = picked(
        &data,
        "good.mcaddon",
        &fixture::zip(&[("mobs.mcpack", &behavior), ("leaves.mcpack", &resource)]),
    );
    let resource_line = format!("resource_pack\t{RESOURCE_UUID}\tLeaves");
    let behavior_line = format!("behavior_pack\t{BEHAVIOR_UUID}\tMobs");
    assert_eq!(
        ok(&data, &["content", "import", "p2", &good]),
        format!("{resource_line}\n{behavior_line}\n")
    );
    assert_eq!(
        ok(&data, &["content", "packs", "p2"]),
        format!("{resource_line}\t1.0.0\n{behavior_line}\t1.0.0\n")
    );
}

#[test]
fn import_adds_the_packs_of_an_addon_with_one_folder_around_them() {
    let data = data_with_profiles("import-addon-folder");
    let behavior = fixture::pack_zip("", "Mobs", BEHAVIOR_UUID, "data");
    let resource = fixture::pack_zip("", "Leaves", RESOURCE_UUID, "resources");
    let two_folders = picked(
        &data,
        "two.mcaddon",
        &fixture::zip(&[("One/b.mcpack", &behavior), ("Two/r.mcpack", &resource)]),
    );
    assert_eq!(
        fails(&data, &["content", "import", "p2", &two_folders]),
        "bmac: the file is not a complete Minecraft world (.mcworld), pack (.mcpack) or add-on (.mcaddon)\n"
    );
    assert_eq!(ok(&data, &["content", "packs", "p2"]), "");

    let one_folder = picked(
        &data,
        "one.mcaddon",
        &fixture::zip(&[
            ("Add-on/mobs.mcpack", &behavior),
            ("Add-on/leaves.mcpack", &resource),
        ]),
    );
    let resource_line = format!("resource_pack\t{RESOURCE_UUID}\tLeaves");
    let behavior_line = format!("behavior_pack\t{BEHAVIOR_UUID}\tMobs");
    assert_eq!(
        ok(&data, &["content", "import", "p2", &one_folder]),
        format!("{resource_line}\n{behavior_line}\n")
    );
    assert_eq!(
        ok(&data, &["content", "packs", "p2"]),
        format!("{resource_line}\t1.0.0\n{behavior_line}\t1.0.0\n")
    );
}

#[test]
fn a_pack_of_a_kind_bmac_does_not_import_says_so_and_adds_nothing() {
    let data = data_with_profiles("import-skins");
    let file = picked(
        &data,
        "s.mcpack",
        &fixture::pack_zip("", "Skins", RESOURCE_UUID, "skin_pack"),
    );
    let args = ["content", "import", "p2", &file];
    assert_eq!(bmac(&data, &args).status.code(), Some(1));
    assert_eq!(
        fails(&data, &args),
        "bmac: the pack is neither a resource pack nor a behavior pack, the only kinds bmac imports\n"
    );
    assert_eq!(ok(&data, &["content", "packs", "p2"]), "");
}

#[test]
fn delete_removes_the_one_world_or_pack_named_and_prints_deleted() {
    let data = three_worlds("delete");
    world(&data, "-w4", "Dash", None, false);
    let resource = pack(&data, "resource_packs", "same", None);
    let behavior = pack(&data, "behavior_packs", "same", None);
    let delete = |kind, id| ok(&data, &["content", "delete", "p2", kind, id]);

    assert_eq!(delete("world", "w2"), "deleted\n");
    assert_eq!(world_folders(&data), ["-w4", "AbCdEfGhIjk=", "w3"]);
    assert_eq!(delete("world", "-w4"), "deleted\n");
    assert_eq!(delete("world", "AbCdEfGhIjk="), "deleted\n");
    assert_eq!(world_folders(&data), ["w3"]);

    assert_eq!(delete("resource-pack", "same"), "deleted\n");
    assert!(!resource.exists());
    assert!(behavior.exists());
    assert_eq!(delete("behavior-pack", "same"), "deleted\n");
    assert!(!behavior.exists());

    let left: Vec<_> = fs::read_dir(paths::profile_data_dir(&data, "p2"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["games"]);
}

#[test]
fn delete_of_an_unknown_item_exits_1_says_why_and_deletes_nothing() {
    let data = three_worlds("delete-unknown");
    let before = world_folders(&data);
    let link = worlds_dir(&data).join("link");
    symlink("w2", &link).unwrap();
    for (profile, kind, id, said) in [
        ("p2", "world", "w9", "no world has the id \"w9\""),
        ("p2", "world", "../w2", "no world has the id \"../w2\""),
        ("p2", "world", "..", "no world has the id \"..\""),
        ("p2", "world", "", "no world has the id \"\""),
        ("p2", "world", "link", "no world has the id \"link\""),
        (
            "p2",
            "behavior-pack",
            "w2",
            "no behavior pack has the id \"w2\"",
        ),
        ("p1", "world", "w2", "no world has the id \"w2\""),
        ("p9", "world", "w2", "no profile has the id \"p9\""),
    ] {
        let args = ["content", "delete", profile, kind, id];
        assert_eq!(bmac(&data, &args).status.code(), Some(1), "{args:?}");
        assert_eq!(fails(&data, &args), format!("bmac: {said}\n"));
    }
    fails(&data, &["content", "delete", "p2", "skin", "w2"]);
    fails(&data, &["content", "delete", "p2", "world"]);
    fs::remove_file(link).unwrap();
    assert_eq!(world_folders(&data), before);
}

#[test]
fn delete_is_refused_while_the_profiles_own_game_runs() {
    let data = three_worlds("delete-playing");
    let before = world_folders(&data);
    let game = fixture::FakeGame::start(&data, "p2");
    let args = ["content", "delete", "p2", "world", "w2"];
    assert_eq!(bmac(&data, &args).status.code(), Some(1));
    assert_eq!(
        fails(&data, &args),
        "bmac: the profile's game is running; \"bmac stop\" stops it\n"
    );
    assert_eq!(world_folders(&data), before);

    drop(game);
    assert_eq!(ok(&data, &args), "deleted\n");
    assert_eq!(world_folders(&data), ["AbCdEfGhIjk=", "w3"]);
}
