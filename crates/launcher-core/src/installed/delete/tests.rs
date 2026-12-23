use std::collections::BTreeMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use super::*;
use crate::apk::MANIFEST_ENTRY;
use crate::apk::extract::{GAME_LIBRARY, Limits, extract_version};
use crate::apk::fixture::{self, Encoding, Manifest, Value};
use crate::gamebundle;
use crate::launch::RUNNING_FILE;

const VERSION: &str = "1.26.71.1";

/// Every other installed version, one of them the start of [`VERSION`]'s name and one starting with it.
const OTHERS: [&str; 3] = ["1.26.71", "1.26.71.10", "1.26.0.2"];

/// A file outside the data folder that links inside it point to.
const OUTSIDE: &str = "outside/keep.txt";

/// A test's folder, removed when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Scratch {
    fn data(&self) -> PathBuf {
        self.0.join("data")
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A version folder and its run folder, the run folder a link to each entry as a launch lays it out, and links from
/// both to `outside`.
fn install(data: &Path, name: &str, outside: &Path) {
    let folder = paths::versions_dir(data).join(name);
    write(&folder.join(GAME_LIBRARY), name);
    write(&folder.join(MANIFEST_ENTRY), name);
    write(&folder.join("assets/pack/a.json"), name);
    symlink(outside, folder.join("assets/linked")).unwrap();

    let run = data.join(RUN_DIR).join(name);
    let library = run.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    symlink(folder.join(GAME_LIBRARY), &library).unwrap();
    symlink(
        data.join("launch-files/substitutes/1.26.0.2/libmaesdk.so"),
        library.with_file_name("libmaesdk.so"),
    )
    .unwrap();
    symlink(folder.join("assets"), run.join("assets")).unwrap();
    symlink(outside, run.join("linked")).unwrap();
}

/// A data folder with [`VERSION`] and [`OTHERS`] installed and one of everything else bmac keeps, beside a folder
/// that is not bmac's.
fn setup(test: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("bmac-delete-{}-{test}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let s = Scratch(fs::canonicalize(dir).unwrap());
    let data = s.data();
    write(&s.0.join(OUTSIDE), "outside");
    for name in OTHERS.iter().chain([&VERSION]) {
        install(&data, name, &s.0.join("outside"));
    }
    for file in [
        "profiles.json",
        "profile-data/p1/games/com.mojang/minecraftWorlds/w1/level.dat",
        "profile-data/1.26.71.1/level.dat",
        "game-cache/p1/cache",
        "game-xdg/data/mcpelauncher/state",
        "logs/p1/2026-12-23.log",
        "launch-files/mvk-angle/libEGL.dylib",
        "launch-files/substitutes/1.26.0.2/libmaesdk.so",
        "launch-files/substitutes/1.26.71.1/libmaesdk.so",
        "downloads/1.26.71.1/base.apk.part",
        "game-app.noindex/bmac.app/Contents/Info.plist",
        "versions/.extract-1.26.71.1-1-0/AndroidManifest.xml",
    ] {
        write(&data.join(file), file);
    }
    s
}

/// Every file, folder and link under `root` with its contents or target, apart from the lock file a claim leaves.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut all = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            let value = if meta.is_symlink() {
                format!("link to {}", fs::read_link(&path).unwrap().display())
            } else if meta.is_dir() {
                folders.push(path.clone());
                "folder".to_owned()
            } else {
                fs::read_to_string(&path).unwrap()
            };
            all.insert(path, value);
        }
    }
    all.retain(|path, _| !path.ends_with(".game-running.lock"));
    all
}

/// [`snapshot`] less `folders` and all they hold, each of which must have been there.
fn without(mut all: BTreeMap<PathBuf, String>, folders: &[&PathBuf]) -> BTreeMap<PathBuf, String> {
    for folder in folders {
        let before = all.len();
        all.retain(|path, _| !path.starts_with(folder));
        assert!(all.len() < before, "{folder:?} was not there");
    }
    all
}

fn version_folder(data: &Path) -> PathBuf {
    paths::versions_dir(data).join(VERSION)
}

fn run_folder(data: &Path) -> PathBuf {
    data.join(RUN_DIR).join(VERSION)
}

fn names(data: &Path) -> Vec<String> {
    let versions = list(data).unwrap();
    versions.iter().map(|v| v.name().to_owned()).collect()
}

#[test]
fn only_the_versions_folder_and_its_run_folder_go() {
    let s = setup("goes");
    let data = s.data();
    let before = snapshot(&s.0);
    delete(&data, VERSION).unwrap();
    assert_eq!(
        snapshot(&s.0),
        without(before, &[&version_folder(&data), &run_folder(&data)])
    );
    assert_eq!(names(&data), ["1.26.71.10", "1.26.71", "1.26.0.2"]);
}

#[test]
fn a_version_never_launched_has_no_run_folder_and_is_deleted() {
    let s = setup("no-run-folder");
    let data = s.data();
    fs::remove_dir_all(data.join(RUN_DIR)).unwrap();
    let before = snapshot(&s.0);
    delete(&data, VERSION).unwrap();
    assert_eq!(snapshot(&s.0), without(before, &[&version_folder(&data)]));
}

#[test]
fn a_linked_run_folder_goes_and_what_it_points_to_stays() {
    let s = setup("linked-run-folder");
    let data = s.data();
    fs::remove_dir_all(run_folder(&data)).unwrap();
    symlink(s.0.join("outside"), run_folder(&data)).unwrap();
    let before = snapshot(&s.0);
    delete(&data, VERSION).unwrap();
    assert_eq!(
        snapshot(&s.0),
        without(before, &[&version_folder(&data), &run_folder(&data)])
    );
}

#[test]
fn a_name_that_is_not_a_plain_folder_name_is_refused() {
    let s = setup("bad-names");
    let data = s.data();
    let before = snapshot(&s.0);
    let absolute = version_folder(&data).to_string_lossy().into_owned();
    for name in [
        "",
        ".",
        "..",
        "/",
        "../profile-data",
        "../versions/1.26.71.1",
        "1.26.71.1/",
        "1.26.71.1/..",
        "1.26.71.1/assets",
        ".extract-1.26.71.1-1-0",
        "*",
        &absolute,
    ] {
        let error = delete(&data, name).unwrap_err();
        assert!(matches!(error, DeleteError::BadName), "{name:?}: {error:?}");
        assert_eq!(snapshot(&s.0), before, "{name:?}");
    }
}

#[test]
fn a_name_that_is_not_an_installed_version_is_refused() {
    let s = setup("unknown-names");
    let data = s.data();
    install(&data, "1.26.80.beta", &s.0.join("outside"));
    fs::create_dir(paths::versions_dir(&data).join("1.26.90.1")).unwrap();
    let before = snapshot(&s.0);
    // The last two are an incomplete folder, and a listed version's name in another case.
    for name in ["1.26.71.2", "1.26", "p1", "1.26.90.1", "1.26.80.BETA"] {
        let error = delete(&data, name).unwrap_err();
        assert!(
            matches!(&error, DeleteError::NotInstalled { version } if version == name),
            "{name:?}: {error:?}"
        );
        assert_eq!(snapshot(&s.0), before, "{name:?}");
    }
    let missing = delete(&s.0.join("absent"), VERSION).unwrap_err();
    assert!(matches!(missing, DeleteError::NotInstalled { .. }));
    assert!(!s.0.join("absent").exists());
}

/// Moves the folder at `path` out of the data folder and puts a link to it in its place.
fn link_away(s: &Scratch, path: &Path) {
    let away = s.0.join("outside/away");
    fs::rename(path, &away).unwrap();
    symlink(&away, path).unwrap();
}

#[test]
fn a_linked_version_folder_is_refused_and_its_target_untouched() {
    let s = setup("linked-version");
    let data = s.data();
    link_away(&s, &version_folder(&data));
    let before = snapshot(&s.0);
    let error = delete(&data, VERSION).unwrap_err();
    assert!(
        matches!(error, DeleteError::LinkedFolder { folder: "version" }),
        "{error:?}"
    );
    assert_eq!(snapshot(&s.0), before);
}

#[test]
fn a_link_at_any_folder_on_the_way_is_refused_and_its_target_untouched() {
    for (folder, path) in [
        ("data", ""),
        ("versions", "versions"),
        ("game-run", "game-run"),
    ] {
        let s = setup(&format!("linked-{folder}"));
        let data = s.data();
        // Joining "" would add a trailing slash, which follows the link.
        let linked = if path.is_empty() {
            data.clone()
        } else {
            data.join(path)
        };
        link_away(&s, &linked);
        let before = snapshot(&s.0);
        let error = delete(&data, VERSION).unwrap_err();
        assert!(
            matches!(error, DeleteError::LinkedFolder { folder: refused } if refused == folder),
            "{folder}: {error:?}"
        );
        assert_eq!(snapshot(&s.0), before, "{folder}");
    }
}

/// `ps -o lstart` for `pid`, as bmac records it.
fn start_time(pid: u32) -> String {
    let output = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .env_clear()
        .envs([("LC_ALL", "C"), ("TZ", "UTC0")])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A process that reads as the running game of a profile on another version, and its record.
struct FakeGame(Child);

impl FakeGame {
    fn start(data: &Path) -> Self {
        let executable = gamebundle::Part::Executable.path(&gamebundle::bundle_dir(data));
        let child = Command::new("/bin/sleep")
            .arg0(executable)
            .arg("60")
            .spawn()
            .unwrap();
        let game = Self(child);
        let (pid, owner) = (game.0.id(), std::process::id());
        let record = serde_json::json!({
            "schema": 1,
            "pid": pid,
            "started": start_time(pid),
            "profile": "p1",
            "log": "/nowhere.log",
            "owner": owner,
            "owner_started": start_time(owner),
        });
        fs::write(data.join(RUNNING_FILE), record.to_string()).unwrap();
        game
    }
}

impl Drop for FakeGame {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_delete_while_a_game_runs_is_refused_and_works_once_it_has_ended() {
    let s = setup("playing");
    let data = s.data();
    let game = FakeGame::start(&data);
    let before = snapshot(&s.0);
    let error = delete(&data, VERSION).unwrap_err();
    assert!(
        matches!(&error, DeleteError::Claim(LaunchError::Playing { profile }) if profile == "p1"),
        "{error:?}"
    );
    assert_eq!(snapshot(&s.0), before);

    drop(game);
    delete(&data, VERSION).unwrap();
    assert!(!version_folder(&data).exists());
}

#[test]
fn a_launch_cannot_claim_the_game_until_every_file_is_deleted() {
    let s = setup("claim");
    let data = s.data();
    let (waiting, is_waiting) = mpsc::channel();
    thread::scope(|scope| {
        let (sent, launch_data) = (waiting, data.clone());
        let launch = std::cell::Cell::new(None);
        delete_with(&data, VERSION, &|aside| {
            let (sent, data, aside) = (sent.clone(), launch_data.clone(), aside.to_path_buf());
            assert!(aside.join(GAME_LIBRARY).is_file());
            launch.set(Some(scope.spawn(move || {
                let claim = launch::claim_waiting(&data, || sent.send(()).unwrap());
                (claim.is_ok(), aside.exists())
            })));
            is_waiting
                .recv_timeout(Duration::from_secs(10))
                .expect("the launch did not have to wait for the delete");
        })
        .unwrap();
        let (claimed, files_left) = launch.take().unwrap().join().unwrap();
        assert!(claimed);
        assert!(
            !files_left,
            "the launch had the claim before the delete ended"
        );
    });
}

#[test]
fn a_delete_waiting_for_another_bmac_looks_at_the_version_again() {
    let s = setup("waited");
    let data = s.data();
    let claim = launch::claim(&data).unwrap();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| delete(&data, VERSION));
        // Long enough for the first look, which passes; a slower one only makes the second look the first.
        thread::sleep(Duration::from_millis(200));
        assert!(!waiting.is_finished());
        fs::rename(version_folder(&data), s.0.join("outside/away")).unwrap();
        drop(claim);
        let error = waiting.join().unwrap().unwrap_err();
        assert!(
            matches!(error, DeleteError::NotInstalled { .. }),
            "{error:?}"
        );
    });
    assert!(run_folder(&data).exists());
}

#[test]
fn a_delete_cut_short_leaves_no_half_version_under_its_name() {
    let s = setup("cut-short");
    let data = s.data();
    delete_with(&data, VERSION, &|aside| {
        assert!(!version_folder(&data).exists());
        assert!(!run_folder(&data).exists());
        assert_eq!(names(&data), ["1.26.71.10", "1.26.71", "1.26.0.2"]);
        assert_eq!(aside.parent(), Some(&*paths::versions_dir(&data)));
        let name = aside.file_name().unwrap().to_str().unwrap();
        let form = format!(".extract-{VERSION}-{}-", std::process::id());
        assert!(
            name.starts_with(&form) && name.ends_with("-aside"),
            "{name}"
        );
        let versions = fs::File::open(paths::versions_dir(&data)).unwrap();
        assert!(versions.try_lock().is_err(), "a sweep could take it");
    })
    .unwrap();
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn files_that_cannot_be_deleted_are_an_error_and_the_version_is_no_longer_installed() {
    let s = setup("leftover");
    let data = s.data();
    set_mode(&version_folder(&data).join("assets/pack"), 0o555);
    let aside = std::cell::RefCell::new(PathBuf::new());
    let error = delete_with(&data, VERSION, &|path| *aside.borrow_mut() = path.into()).unwrap_err();
    let pack = aside.borrow().join("assets/pack");
    assert!(pack.join("a.json").is_file());
    set_mode(&pack, 0o755);
    assert!(
        matches!(&error, DeleteError::Leftover { version, .. } if version == VERSION),
        "{error:?}"
    );
    assert!(!error.to_string().contains(&*data.to_string_lossy()));
    assert!(!version_folder(&data).exists());
}

#[test]
fn what_a_delete_could_not_remove_goes_with_the_next_one_in_the_same_process() {
    // The version itself, which is no longer installed, and another one.
    for next in [VERSION, "1.26.0.2"] {
        let s = setup(&format!("retried-{next}"));
        let data = s.data();
        set_mode(&version_folder(&data).join("assets/pack"), 0o555);
        let aside = std::cell::RefCell::new(PathBuf::new());
        let error =
            delete_with(&data, VERSION, &|path| *aside.borrow_mut() = path.into()).unwrap_err();
        let aside = aside.into_inner();
        let message = error.to_string();
        assert!(
            message.ends_with("; the next version delete tries again"),
            "{message}"
        );

        // Still stuck: the next delete does its own work and leaves the rest where it is.
        delete(&data, "1.26.71.10").unwrap();
        assert!(aside.join("assets/pack/a.json").is_file());

        set_mode(&aside.join("assets/pack"), 0o755);
        delete_and_sweep(&data, next, &aside);
    }
}

/// Deletes `name`, installed unless it is [`VERSION`], which must remove `left`.
fn delete_and_sweep(data: &Path, name: &str, left: &Path) {
    if name != VERSION {
        delete(data, name).unwrap();
    } else {
        // This delete does not wait for the lock, which a child that another test is starting shares until its exec.
        let deadline = Instant::now() + Duration::from_secs(10);
        while left.exists() && Instant::now() < deadline {
            let error = delete(data, name).unwrap_err();
            assert!(
                matches!(error, DeleteError::NotInstalled { .. }),
                "{error:?}"
            );
        }
    }
    assert!(!left.exists(), "{name}");
}

#[test]
fn a_delete_gives_up_when_the_versions_folder_stays_in_use() {
    let s = setup("in-use");
    let data = s.data();
    let before = snapshot(&s.0);
    let versions = fs::File::open(paths::versions_dir(&data)).unwrap();
    versions.lock().unwrap();
    let error = delete_installed(&data, VERSION, Duration::from_millis(100), &|_| {}).unwrap_err();
    assert!(matches!(error, DeleteError::InUse), "{error:?}");
    assert_eq!(snapshot(&s.0), before);
    drop(versions);
    delete(&data, VERSION).unwrap();
}

/// Runs this test binary again for `test` alone, with `CHILD_DATA` naming the data folder.
fn run_again(test: &str, data: &Path) -> Killed {
    let child = Command::new(std::env::current_exe().unwrap())
        .args([&format!("installed::delete::tests::{test}"), "--exact"])
        .env(CHILD_DATA, data)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    Killed(child)
}

const CHILD_DATA: &str = "BMAC_DELETE_TEST_CHILD_DATA";

/// A child process that does not outlive its test.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The path of the temp folder that the process `pid` made for `version`, once there is one.
fn wait_for_temp_folder(data: &Path, version: &str, pid: u32) -> PathBuf {
    let start = format!(".extract-{version}-{pid}-");
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        for entry in fs::read_dir(paths::versions_dir(data)).unwrap().flatten() {
            let name = entry.file_name().into_string().unwrap();
            if name.starts_with(&start) {
                return entry.path();
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
    panic!("no temp folder {start}<n>");
}

#[test]
fn what_a_killed_delete_left_goes_with_the_next_one_and_not_before_it_is_killed() {
    if let Some(data) = std::env::var_os(CHILD_DATA) {
        let stay = |_: &Path| thread::sleep(Duration::from_secs(60));
        let _ = delete_with(Path::new(&data), VERSION, &stay);
        return;
    }
    // The version itself, which is no longer installed, and another one.
    for next in [VERSION, "1.26.0.2"] {
        let s = setup(&format!("killed-{next}"));
        let data = s.data();
        let killed = run_again(
            "what_a_killed_delete_left_goes_with_the_next_one_and_not_before_it_is_killed",
            &data,
        );
        let aside = wait_for_temp_folder(&data, VERSION, killed.0.id());
        assert!(aside.to_str().unwrap().ends_with("-aside"), "{aside:?}");
        let left = snapshot(&aside);
        if next == VERSION {
            let error = delete(&data, next).unwrap_err();
            assert!(
                matches!(error, DeleteError::NotInstalled { .. }),
                "{error:?}"
            );
            assert_eq!(snapshot(&aside), left);
            drop(killed);
            delete_and_sweep(&data, next, &aside);
        } else {
            thread::scope(|scope| {
                let waiting = scope.spawn(|| delete(&data, next));
                // Long enough for a delete that does not wait to have taken the folder.
                thread::sleep(Duration::from_millis(200));
                assert!(!waiting.is_finished());
                assert_eq!(snapshot(&aside), left);
                drop(killed);
                waiting.join().unwrap().unwrap();
            });
            assert!(!aside.exists());
        }
        assert!(s.0.join(OUTSIDE).is_file());
    }
}

#[test]
fn a_refused_delete_removes_no_leftovers_behind_a_link_or_while_a_game_runs() {
    let left = format!("versions/.extract-{VERSION}-{}-0-aside", i32::MAX);
    for path in ["", "versions"] {
        let s = setup(&format!("leftover-behind-link-{path}"));
        let data = s.data();
        write(&data.join(&left).join(MANIFEST_ENTRY), "left");
        let linked = if path.is_empty() {
            data.clone()
        } else {
            data.join(path)
        };
        link_away(&s, &linked);
        let before = snapshot(&s.0);
        for name in [VERSION, "1.26.71.2", "../versions"] {
            delete(&data, name).unwrap_err();
            assert_eq!(snapshot(&s.0), before, "{path:?} {name}");
        }
    }

    let s = setup("leftover-playing");
    let data = s.data();
    write(&data.join(&left).join(MANIFEST_ENTRY), "left");
    let game = FakeGame::start(&data);
    let before = snapshot(&s.0);
    delete(&data, VERSION).unwrap_err();
    assert_eq!(snapshot(&s.0), before);
    drop(game);
    delete(&data, VERSION).unwrap();
    assert!(!data.join(&left).exists());
}

/// Enough files that an extraction is still writing them while deletes run.
const EXTRACTED_FILES: usize = 4_000;

const EXTRACTED: &str = "1.26.80.1";

/// The APK [`extract`] reads: [`EXTRACTED`] with [`EXTRACTED_FILES`] assets.
fn write_apk(data: &Path) {
    let manifest = Manifest::base(Encoding::Utf8)
        .with("versionName", true, Value::Str(EXTRACTED.to_owned()))
        .with(
            "package",
            false,
            Value::Str("com.mojang.minecraftpe".to_owned()),
        )
        .to_axml();
    let names: Vec<String> = (0..EXTRACTED_FILES)
        .map(|n| format!("assets/{}/{n}.json", n % 50))
        .collect();
    let mut entries: Vec<(&str, &[u8])> = vec![(MANIFEST_ENTRY, &manifest), (GAME_LIBRARY, b"so")];
    entries.extend(names.iter().map(|name| (name.as_str(), b"{}".as_slice())));
    fs::write(data.join("downloads/base.apk"), fixture::zip(&entries)).unwrap();
}

fn extract(data: &Path) {
    let apk = data.join("downloads/base.apk");
    let extracted = extract_version(&[apk], data, &Limits::default()).unwrap();
    assert_eq!(extracted.files, EXTRACTED_FILES as u64 + 2);
}

/// Deletes versions, installed and not, for as long as `extracting` says that the process `pid` extracts, and checks
/// that the extraction lost no file while a leftover went.
fn delete_during(data: &Path, pid: u32, mut extracting: impl FnMut() -> bool) {
    let temp = wait_for_temp_folder(data, EXTRACTED, pid);
    let left = paths::versions_dir(data).join(format!(".extract-{EXTRACTED}-{pid}-0-aside"));
    write(&left.join("a.json"), "left");
    delete(data, VERSION).unwrap();
    assert!(
        temp.exists(),
        "the extraction was over before the first delete"
    );
    assert!(!left.exists());
    while extracting() {
        delete(data, VERSION).unwrap_err();
    }
    assert_eq!(names(data)[0], EXTRACTED);
    let folder = paths::versions_dir(data).join(EXTRACTED);
    assert_eq!(files_in(&folder), EXTRACTED_FILES + 2);
}

fn files_in(folder: &Path) -> usize {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type().unwrap().is_dir() {
            true => files_in(&entry.path()),
            false => 1,
        })
        .sum()
}

#[test]
fn a_run_folder_that_cannot_be_deleted_leaves_the_version_installed_and_whole() {
    let s = setup("stuck-run-folder");
    let data = s.data();
    set_mode(&run_folder(&data), 0o555);
    let version = snapshot(&version_folder(&data));
    let error = delete(&data, VERSION).unwrap_err();
    set_mode(&run_folder(&data), 0o755);
    assert!(matches!(error, DeleteError::Write(_)), "{error:?}");
    assert_eq!(snapshot(&version_folder(&data)), version);
    assert!(names(&data).contains(&VERSION.to_owned()));
}

#[test]
fn deletes_do_not_touch_what_this_process_extracts() {
    let s = setup("extracting-here");
    let data = s.data();
    write_apk(&data);
    thread::scope(|scope| {
        let extraction = scope.spawn(|| extract(&data));
        delete_during(&data, std::process::id(), || !extraction.is_finished());
        extraction.join().unwrap();
    });
}

#[test]
fn deletes_do_not_touch_what_another_process_extracts() {
    if let Some(data) = std::env::var_os(CHILD_DATA) {
        extract(Path::new(&data));
        return;
    }
    let s = setup("extracting-elsewhere");
    let data = s.data();
    write_apk(&data);
    let mut child = run_again("deletes_do_not_touch_what_another_process_extracts", &data);
    let pid = child.0.id();
    delete_during(&data, pid, || child.0.try_wait().unwrap().is_none());
    assert!(child.0.wait().unwrap().success());
}
