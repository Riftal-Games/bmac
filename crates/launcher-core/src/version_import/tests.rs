// Plain http to a mock server is allowed in debug builds only.
#[cfg(debug_assertions)]
mod apks;
mod genuine;

use std::collections::BTreeMap;
use std::fs::{File, Permissions};
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;
use std::thread;

use super::*;
use crate::apk::extract;
use crate::apk::fixture::{self, Encoding, Manifest, Value};

const GAME: &str = GAME_PACKAGES[0];
const VERSION: &str = "1.26.71.1";

/// A test's folder, removed when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        run("/usr/bin/chflags", &["-R", "nouchg"], &self.0);
        run("/bin/chmod", &["-R", "u+rwX"], &self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(program: &str, args: &[&str], path: &Path) {
    let status = Command::new(program).args(args).arg(path).status();
    assert!(status.unwrap().success(), "{program}");
}

impl Scratch {
    /// A made-up version folder, named after no version, beside a data folder that does not exist yet.
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("bmac-import-{}-{test}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let s = Self(fs::canonicalize(dir).unwrap());
        fill(&s.folder(), &manifest(GAME, VERSION));
        s
    }

    fn folder(&self) -> PathBuf {
        self.0.join("My game")
    }

    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    fn versions(&self) -> PathBuf {
        paths::versions_dir(&self.data())
    }

    fn import(&self) -> Result<String, ImportError> {
        import_folder(&self.data(), &self.folder())
    }

    fn import_at(&self, step: Step, act: impl FnOnce()) -> Result<String, ImportError> {
        let mut act = Some(act);
        self.import_hooked(LOCK_WAIT, &mut |reached| {
            if reached == step
                && let Some(act) = act.take()
            {
                act();
            }
        })
    }

    fn import_hooked(
        &self,
        lock_wait: Duration,
        reached: &mut dyn FnMut(Step),
    ) -> Result<String, ImportError> {
        import_with(
            &self.data(),
            &self.folder(),
            &Limits::default(),
            lock_wait,
            reached,
        )
    }

    fn installed(&self) -> Vec<String> {
        let listed = installed::list(&self.data()).unwrap();
        listed.iter().map(|v| v.name().to_owned()).collect()
    }

    /// The names in `versions`, temp folders included.
    fn in_versions(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.versions()) else {
            return Vec::new();
        };
        entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

fn manifest(package: &str, version: &str) -> Manifest {
    Manifest::base(Encoding::Utf8)
        .with("package", false, Value::Str(package.to_owned()))
        .with("versionName", true, Value::Str(version.to_owned()))
}

fn fill(folder: &Path, manifest: &Manifest) {
    write(&folder.join(MANIFEST_ENTRY), &manifest.to_axml());
    write(&folder.join(GAME_LIBRARY), b"the game");
    write(&folder.join("lib/arm64-v8a/libfmod.so"), b"sound");
    write(&folder.join("assets/a.json"), b"{}");
    write(&folder.join("assets/pack/deep/b.json"), b"{\"b\":1}");
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Every path below `folder` with a file's bytes, or `None` for a folder.
fn tree(folder: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    walk(folder)
        .into_iter()
        .map(|path| {
            let bytes = path.is_file().then(|| fs::read(&path).unwrap());
            let path = path.strip_prefix(folder).unwrap();
            (path.to_str().unwrap().to_owned(), bytes)
        })
        .collect()
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                waiting.push(entry.path());
            }
            found.push(entry.path());
        }
    }
    found
}

/// What an import must leave as it is, of `folder` and all below it: inode, length, mode, flags, and the times of the
/// last write and the last change of any kind.
fn state(folder: &Path) -> Vec<(PathBuf, [i64; 8])> {
    let mut paths = walk(folder);
    paths.push(folder.to_path_buf());
    paths.sort();
    let of = |path: &PathBuf| {
        let meta = fs::symlink_metadata(path).unwrap();
        [
            meta.ino() as i64,
            meta.len() as i64,
            i64::from(meta.mode()),
            i64::from(meta.st_flags()),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime(),
            meta.ctime_nsec(),
        ]
    };
    paths.iter().map(|path| (path.clone(), of(path))).collect()
}

/// Asserts that the import of `s` was refused with `expected`, written nothing that stays, and left the source alone.
fn assert_refused(s: &Scratch, result: Result<String, ImportError>, expected: &str) {
    let error = result.unwrap_err();
    assert_eq!(error.to_string(), expected, "{error:?}");
    assert_eq!(s.in_versions(), [""; 0]);
}

#[test]
fn a_folder_is_installed_under_the_name_in_its_manifest_with_the_games_files_only() {
    let s = Scratch::new("installs");
    let mut expected = tree(&s.folder());
    write(&s.folder().join("notes.txt"), b"mine");
    write(&s.folder().join("lib/x86_64/libminecraftpe.so"), b"other");
    write(&s.folder().join("res/raw/c.json"), b"{}");
    symlink("/", s.folder().join("disk")).unwrap();
    let before = state(&s.folder());

    assert_eq!(s.import().unwrap(), VERSION);

    assert_eq!(s.installed(), [VERSION]);
    assert_eq!(s.in_versions(), [VERSION]);
    let copied = tree(&s.versions().join(VERSION));
    assert_eq!(copied, expected);
    assert_eq!(state(&s.folder()), before);
    expected.retain(|_, bytes| bytes.is_none());
    assert_eq!(
        expected.into_keys().collect::<Vec<_>>(),
        [
            "assets",
            "assets/pack",
            "assets/pack/deep",
            "lib",
            "lib/arm64-v8a"
        ]
    );
}

#[test]
fn a_folder_that_is_no_game_version_is_refused() {
    let base = || manifest(GAME, VERSION);
    let not_plain = "its version name is not a plain name";
    let cases = [
        (
            "other-app",
            manifest(fixture::PACKAGE, VERSION),
            "its package org.example.bmacfixture is not Minecraft (com.mojang.minecraftpe, \
             com.mojang.minecrafttrialpe, com.mojang.minecraftedu)",
        ),
        ("plus", manifest(GAME, "1.0+2"), not_plain),
        (
            "parent",
            manifest(GAME, "../1.0"),
            "AndroidManifest.xml: attribute versionName is too long or has characters that are not allowed",
        ),
        (
            "no-name",
            base().without("versionName"),
            "its AndroidManifest.xml has no versionName",
        ),
        (
            "split",
            base().with("split", false, Value::Str(fixture::SPLIT.to_owned())),
            "its AndroidManifest.xml is that of a split APK, not the game's own",
        ),
    ];
    for (test, manifest, why) in cases {
        let s = Scratch::new(test);
        write(&s.folder().join(MANIFEST_ENTRY), &manifest.to_axml());
        let expected = format!("not a game version bmac can import: {why}");
        assert_refused(&s, s.import(), &expected);
    }
}

#[test]
fn a_folder_without_one_of_the_games_parts_is_refused() {
    type Damage = fn(&Path);
    let no_library = "it has no lib/arm64-v8a/libminecraftpe.so";
    let cases: [(&str, Damage, &str); 8] = [
        (
            "no-manifest",
            |f| fs::remove_file(f.join(MANIFEST_ENTRY)).unwrap(),
            "it has no AndroidManifest.xml",
        ),
        (
            "text-manifest",
            |f| fs::write(f.join(MANIFEST_ENTRY), "<manifest package=\"a\"/>").unwrap(),
            "AndroidManifest.xml: ends early, after 23 bytes",
        ),
        (
            "huge-manifest",
            |f| {
                let file = File::create(f.join(MANIFEST_ENTRY)).unwrap();
                file.set_len(1 << 40).unwrap();
            },
            "AndroidManifest.xml: is 1099511627776 bytes, more than the 1048576 bytes allowed",
        ),
        (
            "no-library",
            |f| fs::remove_file(f.join(GAME_LIBRARY)).unwrap(),
            no_library,
        ),
        (
            "empty-library",
            |f| fs::write(f.join(GAME_LIBRARY), "").unwrap(),
            no_library,
        ),
        (
            "other-abi",
            |f| fs::rename(f.join("lib/arm64-v8a"), f.join("lib/x86_64")).unwrap(),
            no_library,
        ),
        (
            "no-lib",
            |f| fs::rename(f.join("lib"), f.join("libs")).unwrap(),
            no_library,
        ),
        (
            "no-assets",
            |f| fs::rename(f.join("assets"), f.join("res")).unwrap(),
            "it has no assets folder",
        ),
    ];
    for (test, damage, why) in cases {
        let s = Scratch::new(test);
        damage(&s.folder());
        let expected = format!("not a game version bmac can import: {why}");
        assert_refused(&s, s.import(), &expected);
    }
}

#[test]
fn a_file_or_nothing_in_place_of_the_folder_is_refused() {
    let s = Scratch::new("not-a-folder");
    let import = |name: &str| import_folder(&s.data(), &s.0.join(name));
    write(&s.0.join("game.apk"), b"PK");
    assert_refused(
        &s,
        import("game.apk"),
        "not a game version bmac can import: it is not a folder",
    );
    assert_refused(
        &s,
        import("gone"),
        "could not open the folder: No such file or directory (os error 2)",
    );
    assert!(!s.data().exists());
}

#[test]
fn a_link_at_any_level_is_refused_and_not_followed() {
    for (n, path) in [
        MANIFEST_ENTRY,
        "assets",
        "lib",
        "lib/arm64-v8a",
        GAME_LIBRARY,
        "assets/pack",
        "assets/pack/deep/b.json",
        "assets/dangling",
    ]
    .into_iter()
    .enumerate()
    {
        let s = Scratch::new(&format!("link-{n}"));
        let (link, real) = (s.folder().join(path), s.0.join("real"));
        if link.exists() {
            fs::rename(&link, &real).unwrap();
        }
        symlink(&real, &link).unwrap();
        let expected =
            format!("{path:?} is a symbolic link; bmac imports only real files and folders");
        assert_refused(&s, s.import(), &expected);
    }
}

#[test]
fn a_linked_path_to_the_folder_is_followed() {
    let s = Scratch::new("linked-folder");
    symlink(s.folder(), s.0.join("link")).unwrap();
    assert_eq!(
        import_folder(&s.data(), &s.0.join("link")).unwrap(),
        VERSION
    );
    assert_eq!(tree(&s.versions().join(VERSION)), tree(&s.folder()));
}

#[test]
fn what_is_neither_a_file_nor_a_folder_or_the_wrong_one_is_refused() {
    let refused = |s: &Scratch, path: &str| {
        let expected = format!("{path:?} is not the file or folder it should be");
        assert_refused(s, s.import(), &expected);
    };
    let s = Scratch::new("special");
    let pipe = s.folder().join("assets/pipe");
    run("/usr/bin/mkfifo", &[], &pipe);
    refused(&s, "assets/pipe");
    fs::remove_file(&pipe).unwrap();
    // A socket's path must be short, so it is made elsewhere.
    let short = PathBuf::from(format!("/tmp/bmac-import-{}", std::process::id()));
    let _socket = UnixListener::bind(&short).unwrap();
    fs::rename(&short, s.folder().join("assets/socket")).unwrap();
    refused(&s, "assets/socket");
    fs::remove_file(s.folder().join("assets/socket")).unwrap();

    fs::rename(s.folder().join("assets"), s.0.join("assets")).unwrap();
    write(&s.folder().join("assets"), b"a file");
    refused(&s, "assets");
    fs::remove_file(s.folder().join(MANIFEST_ENTRY)).unwrap();
    fs::create_dir(s.folder().join(MANIFEST_ENTRY)).unwrap();
    refused(&s, MANIFEST_ENTRY);
}

#[test]
fn the_limits_of_an_extraction_hold() {
    let s = Scratch::new("limits");
    let bytes: u64 = tree(&s.folder())
        .values()
        .flatten()
        .map(|bytes| bytes.len() as u64)
        .sum();
    let largest = fs::metadata(s.folder().join(MANIFEST_ENTRY)).unwrap().len();
    write(&s.folder().join("assets/large"), &vec![0; largest as usize]);
    let entries = tree(&s.folder()).len() as u64;
    let exact = Limits {
        max_entries: entries,
        max_entry_bytes: largest,
        max_total_bytes: bytes + largest,
    };
    let import =
        |limits: &Limits| import_with(&s.data(), &s.folder(), limits, LOCK_WAIT, &mut |_| {});
    for (limits, expected) in [
        (
            Limits {
                max_entries: entries - 1,
                ..exact
            },
            format!("the folder has more than {} files and folders", entries - 1),
        ),
        (
            Limits {
                max_entry_bytes: largest - 1,
                ..exact
            },
            format!("the game files would take more than {} bytes", largest - 1),
        ),
        (
            Limits {
                max_total_bytes: bytes + largest - 1,
                ..exact
            },
            format!(
                "the game files would take more than {} bytes",
                bytes + largest - 1
            ),
        ),
    ] {
        assert_refused(&s, import(&limits), &expected);
    }
    assert_eq!(import(&exact).unwrap(), VERSION);

    // A sparse file, past the default for one file.
    let s = Scratch::new("default-limits");
    let file = File::create(s.folder().join("assets/huge")).unwrap();
    file.set_len((1 << 30) + 1).unwrap();
    assert_refused(
        &s,
        s.import(),
        "the game files would take more than 1073741824 bytes",
    );
}

#[test]
fn a_name_the_extraction_would_refuse_is_refused() {
    let s = Scratch::new("names");
    write(&s.folder().join("assets/a\u{1b}[2J"), b"");
    assert_refused(
        &s,
        s.import(),
        "\"assets/a\\u{1b}[2J\" cannot be copied: its name holds a control character",
    );
    fs::remove_file(s.folder().join("assets/a\u{1b}[2J")).unwrap();

    let mut deep = "assets".to_owned();
    while deep.len() <= extract::name::MAX_NAME_BYTES {
        deep.push_str("/folder");
    }
    fs::create_dir_all(s.folder().join(&deep)).unwrap();
    assert_refused(
        &s,
        s.import(),
        &format!("{deep:?} cannot be copied: its name is too long"),
    );
}

#[test]
fn an_installed_version_is_refused_and_kept() {
    let s = Scratch::new("installed");
    let installed = s.versions().join(VERSION);
    fill(&installed, &manifest(GAME, VERSION));
    write(&installed.join("assets/mine"), b"kept");
    let before = state(&installed);

    for folder in [s.folder(), installed.clone()] {
        let error = import_folder(&s.data(), &folder).unwrap_err();
        assert!(
            matches!(&error, ImportError::AlreadyInstalled { version } if version == VERSION),
            "{error:?}"
        );
    }
    assert_eq!(state(&installed), before);
    assert_eq!(s.in_versions(), [VERSION]);
}

#[test]
fn an_incomplete_version_folder_is_replaced_once_the_copy_is_whole() {
    let s = Scratch::new("incomplete");
    let old = s.versions().join(VERSION).join("assets/old");
    write(&old, b"half");

    let result = s.import_at(Step::AllCopied, || {
        write(&s.folder().join("assets/new"), b"");
    });
    assert!(matches!(result, Err(ImportError::Changed)), "{result:?}");
    assert_eq!(fs::read(&old).unwrap(), b"half");

    assert_eq!(s.import().unwrap(), VERSION);
    assert_eq!(s.in_versions(), [VERSION]);
    assert_eq!(tree(&s.versions().join(VERSION)), tree(&s.folder()));
}

#[test]
fn a_source_in_the_versions_folder_or_around_it_is_refused_and_kept() {
    let s = Scratch::new("overlap");
    let half = s.versions().join(VERSION);
    let leftover = format!(".extract-{VERSION}-{}-0-aside", std::process::id());
    let sources = [
        s.versions().join("renamed"),
        // The import would delete the one with the incomplete version around it, and the other as a leftover.
        half.join("backup"),
        s.versions().join(leftover),
    ];
    for source in &sources {
        fill(source, &manifest(GAME, VERSION));
        let before = state(&s.versions());
        let error = import_folder(&s.data(), source).unwrap_err();
        assert!(matches!(error, ImportError::Overlaps), "{error:?}");
        assert_eq!(state(&s.versions()), before);
    }

    // The data folder in the source, where the import would write to the source.
    for data in ["assets/bmac", "data"] {
        let before = state(&s.folder());
        let error = import_folder(&s.folder().join(data), &s.folder()).unwrap_err();
        assert!(matches!(error, ImportError::Overlaps), "{error:?}");
        assert_eq!(state(&s.folder()), before);
    }
}

#[test]
fn a_linked_data_or_versions_folder_is_refused() {
    let s = Scratch::new("linked-data");
    let real = s.0.join("real");
    fs::create_dir(&real).unwrap();
    symlink(&real, s.data()).unwrap();
    let message = |folder| {
        format!(
            "the {folder} folder is a symbolic link; bmac writes game versions only to a real folder"
        )
    };
    assert_refused(&s, s.import(), &message("data"));
    fs::remove_file(s.data()).unwrap();
    fs::create_dir(s.data()).unwrap();
    symlink(&real, s.versions()).unwrap();
    assert_refused(&s, s.import(), &message("versions"));
    fs::remove_file(s.versions()).unwrap();
    fs::create_dir(s.versions()).unwrap();
    symlink(s.folder(), s.versions().join(VERSION)).unwrap();
    assert_eq!(
        s.import().unwrap_err().to_string(),
        message("version"),
        "a version folder that is a link"
    );
    assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
}

#[test]
fn a_source_that_changes_during_the_import_is_refused() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 7] = [
        ("written", |f| {
            fs::write(f.join("assets/a.json"), "[]").unwrap()
        }),
        ("time-put-back", |f| {
            let path = f.join(GAME_LIBRARY);
            let modified = fs::metadata(&path).unwrap().modified().unwrap();
            fs::write(&path, "THE GAME").unwrap();
            let file = File::options().write(true).open(path).unwrap();
            file.set_modified(modified).unwrap();
        }),
        ("added", |f| write(&f.join("assets/pack/new"), b"")),
        ("removed", |f| {
            fs::remove_file(f.join("assets/a.json")).unwrap()
        }),
        ("linked", |f| {
            fs::rename(f.join("assets/pack"), f.join("pack")).unwrap();
            symlink(f.join("pack"), f.join("assets/pack")).unwrap();
        }),
        ("pipe", |f| {
            fs::remove_file(f.join("assets/a.json")).unwrap();
            run("/usr/bin/mkfifo", &[], &f.join("assets/a.json"));
        }),
        ("gone", |f| fs::rename(f, f.with_extension("away")).unwrap()),
    ];
    for (test, change) in changes {
        for step in [Step::Planned, Step::FileCopied, Step::AllCopied] {
            let s = Scratch::new(&format!("change-{test}-{step:?}"));
            let result = s.import_at(step, || change(&s.folder()));
            assert!(
                matches!(result, Err(ImportError::Changed)),
                "{test} at {step:?}: {result:?}"
            );
            assert!(s.in_versions().is_empty(), "{test} at {step:?}");
        }
    }
}

#[test]
fn a_file_or_folder_that_cannot_be_read_is_named_and_nothing_stays() {
    let s = Scratch::new("unreadable");
    for path in ["assets/pack/deep/b.json", "assets/pack", MANIFEST_ENTRY] {
        let full = s.folder().join(path);
        let mode = fs::metadata(&full).unwrap().permissions();
        fs::set_permissions(&full, Permissions::from_mode(0o000)).unwrap();
        let result = s.import();
        fs::set_permissions(&full, mode).unwrap();
        let expected = format!("could not read {path:?}: Permission denied (os error 13)");
        assert_refused(&s, result, &expected);
    }
}

#[test]
fn locks_permissions_and_access_lists_stay_behind_and_the_copy_can_be_deleted() {
    let s = Scratch::new("locked");
    let folder = s.folder();
    fs::set_permissions(
        folder.join("assets/pack/deep/b.json"),
        Permissions::from_mode(0o4444),
    )
    .unwrap();
    run(
        "/bin/chmod",
        &["+a", "everyone deny delete,write"],
        &folder.join("lib/arm64-v8a/libfmod.so"),
    );
    run(
        "/bin/chmod",
        &["+a", "everyone deny delete,delete_child,add_file"],
        &folder.join("assets/pack"),
    );
    fs::set_permissions(
        folder.join("assets/pack/deep"),
        Permissions::from_mode(0o555),
    )
    .unwrap();
    run(
        "/usr/bin/chflags",
        &["hidden"],
        &folder.join("assets/a.json"),
    );
    for locked in [GAME_LIBRARY, "assets/pack/deep", "assets", ""] {
        run("/usr/bin/chflags", &["uchg"], &folder.join(locked));
    }
    let before = state(&folder);

    let imported = s.import();
    assert_eq!(state(&folder), before);
    let listed = Command::new("/bin/ls")
        .arg("-lRe")
        .arg(s.versions())
        .output()
        .unwrap();
    let listed = String::from_utf8(listed.stdout).unwrap();
    run("/bin/chmod", &["-R", "-N"], &folder);

    assert_eq!(imported.unwrap(), VERSION);
    assert!(!listed.contains("everyone"), "{listed}");
    let copy = s.versions().join(VERSION);
    assert_eq!(tree(&copy), tree(&folder));
    for path in walk(&copy) {
        let meta = fs::symlink_metadata(&path).unwrap();
        assert_eq!(meta.st_flags(), 0, "{path:?}");
        let mode = if meta.is_dir() { 0o700 } else { FILE_MODE };
        assert_eq!(meta.mode() & mode, mode, "{path:?}");
        assert_eq!(meta.mode() & 0o7000, 0, "{path:?}");
    }
    installed::delete(&s.data(), VERSION).unwrap();
    assert!(s.in_versions().is_empty());
}

/// A Mac's usual volume takes `B` and `b` for one name, so no source on it can hold both; here the copy finds the name
/// taken by a file that a source on another kind of volume would have brought.
#[test]
fn a_name_that_is_taken_in_the_copy_is_refused() {
    let s = Scratch::new("collision");
    let versions = s.versions();
    let result = s.import_at(Step::FileCopied, || {
        let temp = fs::read_dir(&versions).unwrap().next().unwrap().unwrap();
        write(&temp.path().join("lib/arm64-v8a/LIBFMOD.so"), b"");
        write(&temp.path().join("assets/A.json"), b"");
        write(&temp.path().join("assets/pack/deep/B.json"), b"");
    });
    let error = result.unwrap_err();
    assert!(
        matches!(
            error,
            ImportError::Item {
                problem: ItemProblem::Collision,
                ..
            }
        ),
        "{error:?}"
    );
    assert!(s.in_versions().is_empty());
}

#[test]
fn a_copy_lists_as_installed_only_once_it_is_whole() {
    let s = Scratch::new("listed");
    let mut steps = Vec::new();
    s.import_hooked(LOCK_WAIT, &mut |step| {
        assert!(s.installed().is_empty(), "{step:?}");
        steps.push(step);
    })
    .unwrap();
    assert_eq!(steps.first(), Some(&Step::Planned));
    assert_eq!(steps.iter().filter(|s| **s == Step::FileCopied).count(), 5);
    assert_eq!(
        steps[steps.len() - 3..],
        [Step::AllCopied, Step::Checked, Step::Placing]
    );
    assert_eq!(s.installed(), [VERSION]);
}

/// Runs itself again as a child process, which ends without any cleanup right before the copy would be placed.
#[test]
fn a_killed_import_leaves_no_version_and_the_next_one_cleans_up() {
    const CHILD: &str = "BMAC_IMPORT_TEST_CHILD";
    if let Some(root) = std::env::var_os(CHILD) {
        // Not a `Scratch`, which would remove the folder.
        let root = PathBuf::from(root);
        let _ = import_with(
            &root.join("data"),
            &root.join("My game"),
            &Limits::default(),
            LOCK_WAIT,
            &mut |step| {
                if step == Step::Checked {
                    let pid = rustix::process::getpid();
                    let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
                    // The signal can take a moment to end this thread.
                    thread::sleep(Duration::from_secs(60));
                }
            },
        );
        return;
    }
    let s = Scratch::new("killed");
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "version_import::tests::a_killed_import_leaves_no_version_and_the_next_one_cleans_up",
        ])
        .env(CHILD, &s.0)
        .output()
        .unwrap()
        .status;
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(9)
    );
    assert!(s.installed().is_empty());
    let left = s.in_versions();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(installed::is_complete(&s.versions().join(&left[0])));

    assert_eq!(s.import().unwrap(), VERSION);
    assert_eq!(s.in_versions(), [VERSION]);
}

#[test]
fn of_two_imports_and_a_download_of_one_version_the_first_to_finish_is_kept() {
    let s = Scratch::new("side-by-side");
    let mut inner = None;
    let outer = s.import_at(Step::Checked, || inner = Some(s.import()));
    assert_eq!(inner.unwrap().unwrap(), VERSION);
    assert!(
        matches!(outer, Err(ImportError::AlreadyInstalled { .. })),
        "{outer:?}"
    );
    assert_eq!(s.in_versions(), [VERSION]);

    installed::delete(&s.data(), VERSION).unwrap();
    let apk = s.0.join("base.apk");
    let axml = manifest(GAME, VERSION).to_axml();
    let entries = [
        (MANIFEST_ENTRY, &*axml),
        (GAME_LIBRARY, b"downloaded".as_slice()),
    ];
    fs::write(&apk, fixture::zip(&entries)).unwrap();
    let outer = s.import_at(Step::Checked, || {
        extract::extract_version(&[&apk], &s.data(), &Limits::default()).unwrap();
    });
    assert!(
        matches!(outer, Err(ImportError::AlreadyInstalled { .. })),
        "{outer:?}"
    );
    assert_eq!(s.in_versions(), [VERSION]);
    let library = s.versions().join(VERSION).join(GAME_LIBRARY);
    assert_eq!(fs::read(library).unwrap(), b"downloaded");
}

/// The other one finishes after this one has found the version's name free.
#[test]
fn an_import_that_loses_the_name_at_the_last_moment_is_refused_as_already_installed() {
    let s = Scratch::new("lost-rename");
    let mut inner = None;
    let outer = s.import_at(Step::Placing, || inner = Some(s.import()));
    assert_eq!(inner.unwrap().unwrap(), VERSION);
    assert!(
        matches!(&outer, Err(ImportError::AlreadyInstalled { version }) if version == VERSION),
        "{outer:?}"
    );
    assert_eq!(s.in_versions(), [VERSION]);

    installed::delete(&s.data(), VERSION).unwrap();
    let half = s.versions().join(VERSION).join("assets/half");
    let outer = s.import_at(Step::Placing, || write(&half, b"half"));
    assert!(matches!(outer, Err(ImportError::Write(_))), "{outer:?}");
    assert_eq!(s.in_versions(), [VERSION]);
    assert!(half.exists());
}

#[test]
fn a_delete_during_an_import_leaves_its_temp_folder_alone() {
    let s = Scratch::new("beside-delete");
    fill(&s.versions().join("1.0"), &manifest(GAME, "1.0"));
    let result = s.import_at(Step::AllCopied, || {
        installed::delete(&s.data(), "1.0").unwrap();
    });
    assert_eq!(result.unwrap(), VERSION);
    assert_eq!(s.in_versions(), [VERSION]);
}

#[test]
fn an_import_waits_for_the_versions_lock_only_to_replace_a_folder_and_not_for_ever() {
    let s = Scratch::new("lock");
    let half = s.versions().join(VERSION);
    write(&half.join("assets/old"), b"half");
    // Waits, as a child that another test is starting shares a lock until its exec.
    let versions = s.versions();
    let held = VersionsLock::take_until(&versions, || false)
        .unwrap()
        .unwrap();
    let result = s.import_hooked(Duration::ZERO, &mut |_| {});
    assert!(matches!(result, Err(ImportError::InUse)), "{result:?}");
    assert_eq!(s.in_versions(), [VERSION]);
    assert!(half.join("assets/old").exists());

    thread::scope(|scope| {
        let (checked, is_checked) = mpsc::channel();
        let import = scope.spawn(|| {
            let checked = checked;
            s.import_hooked(LOCK_WAIT, &mut |step| {
                if step == Step::Checked {
                    checked.send(()).unwrap();
                }
            })
        });
        is_checked.recv().unwrap();
        assert!(s.installed().is_empty());
        drop(held);
        assert_eq!(import.join().unwrap().unwrap(), VERSION);
    });
    fs::remove_dir_all(&half).unwrap();
    let _held = VersionsLock::take_until(&versions, || false).unwrap();
    assert_eq!(
        s.import_hooked(Duration::ZERO, &mut |_| {}).unwrap(),
        VERSION
    );
}

#[test]
fn a_versions_folder_that_cannot_be_written_to_is_a_write_error() {
    let s = Scratch::new("unwritable");
    fs::create_dir_all(s.versions()).unwrap();
    fs::set_permissions(s.versions(), Permissions::from_mode(0o555)).unwrap();
    assert_refused(
        &s,
        s.import(),
        "could not write the game version folder: Permission denied (os error 13)",
    );
}

#[test]
fn only_files_on_another_volume_count_as_space_needed() {
    let s = Scratch::new("space");
    let (mut source, _) = Source::open(s.folder()).unwrap();
    source.plan(&Limits::default()).unwrap();
    let volume = fs::metadata(&s.0).unwrap().dev();
    let bytes: usize = tree(&s.folder()).values().flatten().map(Vec::len).sum();
    let bytes = bytes as u64;
    assert_eq!(source.bytes_off(volume), 0);
    assert_eq!(source.bytes_off(volume + 1), bytes);

    refuse_without_space(&source, volume, 0).unwrap();
    refuse_without_space(&source, volume + 1, bytes).unwrap();
    let full = refuse_without_space(&source, volume + 1, bytes - 1).unwrap_err();
    assert!(
        matches!(&full, ImportError::Write(error) if error.kind() == io::ErrorKind::StorageFull),
        "{full:?}"
    );
}

#[test]
fn a_byte_copy_takes_exactly_the_length_that_was_looked_at() {
    let s = Scratch::new("byte-copy");
    let (mut source, _) = Source::open(s.folder()).unwrap();
    source.plan(&Limits::default()).unwrap();
    let library = source.files().iter().find(|file| file.path == GAME_LIBRARY);
    let copy = |from: &mut dyn io::Read| {
        let mut to = Vec::new();
        copy::write_copy(library.unwrap(), from, &mut to, &mut Vec::new()).map(|()| to)
    };
    assert_eq!(copy(&mut b"the game".as_slice()).unwrap(), b"the game");
    let short = copy(&mut b"the gam".as_slice());
    assert!(matches!(short, Err(ImportError::Changed)), "{short:?}");
    let long = copy(&mut b"the game!".as_slice());
    assert!(matches!(long, Err(ImportError::Changed)), "{long:?}");
    // One that grows as fast as it is read is not read to its end.
    let mut growing = io::Read::take(io::repeat(0), 64 << 20);
    let grown = copy(&mut growing);
    assert!(matches!(grown, Err(ImportError::Changed)), "{grown:?}");
    assert!(growing.limit() > 0);
}
