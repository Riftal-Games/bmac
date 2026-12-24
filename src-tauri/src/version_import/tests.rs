use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::{Duration, Instant};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::{GAME_LIBRARY, GAME_PACKAGES};
use launcher_core::apk::fixture::{Encoding, Manifest, PACKAGE, Value};
use launcher_core::{installed, paths, version_import};
use serde_json::{Value as Json, json};

use super::{Imported, versions_import_from};
use crate::download::Downloads;
use crate::ipc::ErrorKind;
use crate::versions_delete_from;

mod apks;

const VERSION: &str = "1.26.71.1";
/// The folder the player picks. No answer may hold this name, nor [`SECRET_ITEM`], a file in it.
const PICKED: &str = "players-own-folder";
const SECRET_ITEM: &str = "players-own-file.json";
const LONG: Duration = Duration::from_secs(20);

type Answer = Result<Option<Imported>, ErrorKind>;

/// A made-up version folder beside a data folder that does not exist yet, removed when the test ends.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        for folder in [self.versions(), self.folder().join("assets")] {
            let _ = fs::set_permissions(folder, fs::Permissions::from_mode(0o755));
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Scratch {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "bmac-app-version-import-{}-{test}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        let scratch = Self(fs::canonicalize(dir).unwrap());
        fill(&scratch.folder(), GAME_PACKAGES[0]);
        scratch
    }

    fn folder(&self) -> PathBuf {
        self.0.join(PICKED)
    }

    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    fn versions(&self) -> PathBuf {
        paths::versions_dir(&self.data())
    }

    fn import(&self) -> Json {
        self.import_of(self.folder())
    }

    /// What the UI gets from an import of `folder`. Checks that the place is free again after it.
    fn import_of(&self, folder: PathBuf) -> Json {
        self.answer(move || Ok(Some(folder)))
    }

    fn answer(
        &self,
        pick: impl FnOnce() -> Result<Option<PathBuf>, ErrorKind> + Send + 'static,
    ) -> Json {
        let downloads = Downloads::default();
        let answer =
            tauri::async_runtime::block_on(versions_import_from(self.data(), &downloads, pick));
        assert!(
            downloads.start_import().is_ok(),
            "{answer:?} kept the place"
        );
        match answer {
            Ok(imported) => json!(imported),
            Err(kind) => json!({ "error": kind }),
        }
    }

    fn installed(&self) -> Vec<String> {
        let listed = installed::list(&self.data()).unwrap();
        listed.iter().map(|v| v.name().to_owned()).collect()
    }
}

fn fill(folder: &Path, package: &str) {
    let manifest = Manifest::base(Encoding::Utf8)
        .with("package", false, Value::Str(package.to_owned()))
        .with("versionName", true, Value::Str(VERSION.to_owned()));
    write(&folder.join(MANIFEST_ENTRY), &manifest.to_axml());
    write(&folder.join(GAME_LIBRARY), b"not a real library");
    write(&folder.join("assets").join(SECRET_ITEM), b"{}");
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn error(kind: &str) -> Json {
    json!({ "error": kind })
}

#[test]
fn an_import_installs_the_version_and_answers_with_its_name_only() {
    let s = Scratch::new("import");
    assert_eq!(s.import(), json!({ "name": VERSION }));
    assert_eq!(s.installed(), [VERSION]);
    let copy = s.versions().join(VERSION).join("assets").join(SECRET_ITEM);
    assert_eq!(fs::read(copy).unwrap(), b"{}");
}

#[test]
fn a_cancelled_panel_is_null_and_writes_nothing() {
    let s = Scratch::new("cancel");
    assert_eq!(s.answer(|| Ok(None)), Json::Null);
    assert!(!s.data().exists());
}

#[test]
fn a_panel_that_fails_or_panics_frees_the_place() {
    let s = Scratch::new("panic");
    assert_eq!(s.answer(|| Err(ErrorKind::Internal)), error("internal"));
    assert_eq!(s.answer(|| panic!("the panel broke")), error("internal"));
    assert!(!s.data().exists());
}

#[test]
fn a_folder_that_is_no_game_version_is_not_a_version() {
    let s = Scratch::new("not-a-version");
    let empty = s.0.join("empty");
    fs::create_dir(&empty).unwrap();
    let other_app = s.0.join("other-app");
    fill(&other_app, PACKAGE);
    let no_library = s.0.join("no-library");
    fill(&no_library, GAME_PACKAGES[0]);
    fs::remove_file(no_library.join(GAME_LIBRARY)).unwrap();
    let a_file = s.folder().join(MANIFEST_ENTRY);
    for folder in [empty, other_app, no_library, a_file] {
        let shown = folder.display().to_string();
        assert_eq!(s.import_of(folder), error("not_a_version"), "{shown}");
    }
    assert!(!s.versions().exists());
}

#[test]
fn an_installed_version_is_already_installed() {
    let s = Scratch::new("already-installed");
    assert_eq!(s.import(), json!({ "name": VERSION }));
    assert_eq!(s.import(), error("already_installed"));
}

#[test]
fn a_folder_bmac_may_not_read_or_that_is_gone_is_disk() {
    let s = Scratch::new("disk");
    set_mode(&s.folder().join("assets"), 0o000);
    assert_eq!(s.import(), error("disk"));
    assert_eq!(s.import_of(s.0.join("gone")), error("disk"));
    assert!(!s.versions().exists());
}

#[test]
fn a_versions_folder_bmac_may_not_write_to_or_that_is_a_link_is_folder_unwritable() {
    let s = Scratch::new("folder-unwritable");
    fs::create_dir_all(s.versions()).unwrap();
    set_mode(&s.versions(), 0o555);
    assert_eq!(s.import(), error("folder_unwritable"));
    set_mode(&s.versions(), 0o755);
    fs::remove_dir(s.versions()).unwrap();
    let elsewhere = s.0.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    symlink(&elsewhere, s.versions()).unwrap();
    assert_eq!(s.import(), error("folder_unwritable"));
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[test]
fn a_link_in_the_folder_is_uncopyable() {
    let s = Scratch::new("uncopyable");
    symlink("/etc/hosts", s.folder().join("assets/linked")).unwrap();
    assert_eq!(s.import(), error("uncopyable"));
    assert!(s.installed().is_empty());
}

#[test]
fn a_folder_in_bmacs_own_versions_folder_is_own_folder() {
    let s = Scratch::new("own-folder");
    let inside = s.versions().join("copy");
    fill(&inside, GAME_PACKAGES[0]);
    assert_eq!(s.import_of(inside), error("own_folder"));
}

#[test]
fn no_answer_holds_a_path_or_a_name_from_the_picked_folder() {
    let s = Scratch::new("no-path");
    let assets = s.folder().join("assets");
    let mut answers = vec![s.import_of(s.0.join("gone"))];

    let secret = assets.join(SECRET_ITEM);
    fs::remove_file(&secret).unwrap();
    symlink("/etc/hosts", &secret).unwrap();
    // The core's own words for this failure name the file.
    let words = version_import::import_folder(&s.data(), &s.folder()).unwrap_err();
    assert!(words.to_string().contains(SECRET_ITEM), "{words}");
    answers.push(s.import());
    fs::remove_file(&secret).unwrap();

    set_mode(&assets, 0o000);
    answers.push(s.import());
    set_mode(&assets, 0o755);
    fs::create_dir_all(s.versions()).unwrap();
    set_mode(&s.versions(), 0o555);
    answers.push(s.import());
    set_mode(&s.versions(), 0o755);
    answers.push(s.import());
    answers.push(s.import());

    for answer in &answers {
        let text = answer.to_string();
        for leak in ["/", PICKED, SECRET_ITEM] {
            assert!(!text.contains(leak), "{leak:?} reached the UI: {text}");
        }
    }
    let imported = answers.iter().filter(|a| **a == json!({"name": VERSION}));
    assert_eq!((answers.len(), imported.count()), (6, 1));
}

/// Leaked, as a thread that [`ask`] gave up on may still use it.
fn downloads() -> &'static Downloads {
    Box::leak(Box::default())
}

/// An import after its first poll, with its answer if it has one by then.
fn ask(
    data: PathBuf,
    downloads: &'static Downloads,
    pick: impl FnOnce() -> Result<Option<PathBuf>, ErrorKind> + Send + 'static,
) -> (impl Future<Output = Answer>, Poll<Answer>) {
    let (polled, first) = mpsc::channel();
    thread::spawn(move || {
        let mut importing = Box::pin(versions_import_from(data, downloads, pick));
        let answer = importing
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()));
        let _ = polled.send((importing, answer));
    });
    first
        .recv_timeout(LONG)
        .expect("asking for an import blocked its thread")
}

/// Checks that an import opens no panel and that a delete, which a download shares its place with, does not start.
fn assert_busy(s: &Scratch, downloads: &'static Downloads) {
    let (_, answer) = ask(s.data(), downloads, || panic!("a second panel opened"));
    assert_eq!(answer, Poll::Ready(Err(ErrorKind::Busy)));
    let delete = versions_delete_from(s.data(), downloads, VERSION.to_owned());
    assert_eq!(tauri::async_runtime::block_on(delete), Err(ErrorKind::Busy));
}

fn wait_until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + LONG;
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn an_import_is_busy_and_opens_no_panel_while_other_version_work_holds_the_place() {
    let s = Scratch::new("busy");
    let downloads = downloads();
    let place = downloads.start_delete().unwrap();
    assert_busy(&s, downloads);
    drop(place);
    let folder = s.folder();
    let import = versions_import_from(s.data(), downloads, move || Ok(Some(folder)));
    assert!(tauri::async_runtime::block_on(import).is_ok());
}

#[test]
fn while_the_panel_is_open_and_while_it_copies_an_import_blocks_no_thread_but_its_own_and_keeps_the_place()
 {
    let s = Scratch::new("running");
    let downloads = downloads();
    let (answer, panel) = mpsc::channel();
    let (importing, first) = ask(s.data(), downloads, move || panel.recv().unwrap());
    assert_eq!(first, Poll::Pending);
    assert_busy(&s, downloads);

    // An incomplete folder of the version makes the import wait for the versions lock once its copy is whole.
    fs::create_dir_all(s.versions().join(VERSION)).unwrap();
    let lock = File::open(s.versions()).unwrap();
    lock.lock().unwrap();
    answer.send(Ok(Some(s.folder()))).unwrap();
    wait_until("nothing was copied", || {
        fs::read_dir(s.versions()).unwrap().count() == 2
    });
    assert_busy(&s, downloads);
    drop(lock);

    let imported = tauri::async_runtime::block_on(importing).unwrap();
    assert_eq!(json!(imported), json!({ "name": VERSION }));
    assert!(downloads.start_import().is_ok());
    assert_eq!(s.installed(), [VERSION]);
}

#[test]
fn an_import_goes_on_and_frees_the_place_when_nothing_waits_for_its_answer() {
    let s = Scratch::new("abandoned");
    let downloads = downloads();
    let (answer, panel) = mpsc::channel();
    let (importing, first) = ask(s.data(), downloads, move || panel.recv().unwrap());
    assert_eq!(first, Poll::Pending);
    drop(importing);
    assert_busy(&s, downloads);
    answer.send(Ok(Some(s.folder()))).unwrap();
    wait_until("the place was never freed", || {
        downloads.start_import().is_ok()
    });
    assert_eq!(s.installed(), [VERSION]);
}
