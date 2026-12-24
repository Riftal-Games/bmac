use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::stand_in::{PICK_FILES_ENV, PICK_FOLDER_ENV, files_from, folder_from};
use super::{Panel, Picked, pick, pick_apks, pick_folder, pick_folder_with, pick_with};
use crate::ipc::ErrorKind;

fn paths(paths: &[&str]) -> Picked<Vec<PathBuf>> {
    Ok(Some(paths.iter().map(PathBuf::from).collect()))
}

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-app-panel-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A list file holding `text`.
fn list(test: &str, text: &str) -> PathBuf {
    let file = scratch(test).join("picks.txt");
    fs::write(&file, text).unwrap();
    file
}

/// What a pick of files gives with the variable set to `value`. Fails if it leaves the pick to the panel.
fn overridden(value: &Path) -> Picked<Vec<PathBuf>> {
    files_from(Some(value.into())).expect("the pick was left to the panel")
}

#[test]
fn the_override_gives_the_paths_the_file_lists_and_opens_no_panel() {
    let file = list("lines", "/tmp/a world.mcworld\n/tmp/b.mcpack\r\n\n");
    assert_eq!(
        overridden(&file),
        paths(&["/tmp/a world.mcworld", "/tmp/b.mcpack"])
    );
    fs::write(&file, "/tmp/c.mcaddon").unwrap();
    assert_eq!(overridden(&file), paths(&["/tmp/c.mcaddon"]));
}

#[test]
fn an_empty_list_file_is_a_cancel() {
    assert_eq!(overridden(&list("empty", "")), Ok(None));
}

#[test]
fn an_override_set_wrong_is_internal_and_opens_no_panel() {
    let missing = scratch("missing").join("picks.txt");
    assert_eq!(overridden(&missing), Err(ErrorKind::Internal));
    assert_eq!(overridden(Path::new("picks.txt")), Err(ErrorKind::Internal));
    let relative = list("relative", "/tmp/a.mcworld\nb.mcworld\n");
    assert_eq!(overridden(&relative), Err(ErrorKind::Internal));
}

#[test]
fn without_a_value_the_pick_is_left_to_the_panel() {
    for value in [None, Some(OsString::new())] {
        assert_eq!(files_from(value.clone()), None);
        assert_eq!(folder_from(value), None);
    }
}

#[test]
fn a_folder_pick_is_one_path_a_cancel_or_internal() {
    let folder = |list: PathBuf| folder_from(Some(list.into())).unwrap();
    assert_eq!(
        folder(list("one-folder", "/tmp/My game\n")),
        Ok(Some(PathBuf::from("/tmp/My game")))
    );
    assert_eq!(folder(list("no-folder", "")), Ok(None));
    for wrong in ["/tmp/a\n/tmp/b\n", "relative\n"] {
        assert_eq!(
            folder(list("wrong-folder", wrong)),
            Err(ErrorKind::Internal)
        );
    }
}

/// Notes what it is asked for instead of opening, and is cancelled each time.
#[derive(Default)]
struct Asked(RefCell<Vec<String>>);

impl Panel for Asked {
    fn files(
        &self,
        kind: &'static str,
        extensions: &'static [&'static str],
    ) -> Picked<Vec<PathBuf>> {
        let asked = format!("files, {kind}: {}", extensions.join(" "));
        self.0.borrow_mut().push(asked);
        Ok(None)
    }

    fn folder(&self) -> Picked<PathBuf> {
        self.0.borrow_mut().push("folder".to_owned());
        Ok(None)
    }
}

#[test]
fn each_pick_asks_the_panel_for_its_own_kind_of_file_or_a_folder() {
    if std::env::var_os(CHILD).is_some() {
        let panel = Asked::default();
        assert_eq!(pick(&panel), Ok(None));
        assert_eq!(pick_apks(&panel), Ok(None));
        assert_eq!(pick_folder(&panel), Ok(None));
        assert_eq!(
            *panel.0.borrow(),
            [
                "files, Minecraft worlds and packs: mcworld mcpack mcaddon",
                "files, APK files: apk",
                "folder",
            ]
        );
        return;
    }
    run_again(
        "each_pick_asks_the_panel_for_its_own_kind_of_file_or_a_folder",
        PICK_FILES_ENV,
        Path::new(""),
    );
}

/// Read from the source, as a command needs a real window to run.
#[test]
fn each_command_that_opens_a_panel_uses_its_own_pick() {
    let content = include_str!("../../content.rs");
    let version_import = include_str!("../../version_import.rs");
    for (source, command, own) in [
        (content, "content_import", "pick"),
        (version_import, "versions_import", "pick_folder"),
        (version_import, "versions_import_apks", "pick_apks"),
    ] {
        let picks: Vec<_> = source
            .split_once(&format!("pub async fn {command}("))
            .and_then(|(_, rest)| rest.split_once("\n}\n"))
            .map(|(body, _)| body.split("panel::").skip(1))
            .unwrap_or_else(|| panic!("no command {command}"))
            .collect();
        assert_eq!(picks.len(), 1, "{command}: {picks:?}");
        assert!(
            picks[0].starts_with(&format!("{own}(&window)")),
            "{command}: {picks:?}"
        );
    }
}

const CHILD: &str = "BMAC_APP_PANEL_TEST_CHILD";

/// Runs the test `name` of this file again as a child process with only `variable` set, to `list`, and [`CHILD`] so that it
/// can tell: `std::env::set_var` is unsafe in edition 2024 and this crate forbids unsafe code.
fn run_again(name: &str, variable: &str, list: &Path) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("content::panel::tests::{name}"),
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env_remove(PICK_FILES_ENV)
        .env_remove(PICK_FOLDER_ENV)
        .env(variable, list)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("1 passed"), "{stdout}\n{stderr}");
}

#[test]
fn a_debug_build_picks_from_the_file_the_variable_names() {
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(
            pick_with(|| panic!("the panel opened despite the variable")),
            paths(&["/tmp/from-the-list.mcworld"])
        );
        return;
    }
    run_again(
        "a_debug_build_picks_from_the_file_the_variable_names",
        PICK_FILES_ENV,
        &list("env", "/tmp/from-the-list.mcworld\n"),
    );
}

#[test]
fn a_debug_build_picks_the_folder_in_the_file_the_variable_names() {
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(
            pick_folder_with(|| panic!("the panel opened despite the variable")),
            Ok(Some(PathBuf::from("/tmp/My game")))
        );
        return;
    }
    run_again(
        "a_debug_build_picks_the_folder_in_the_file_the_variable_names",
        PICK_FOLDER_ENV,
        &list("env-folder", "/tmp/My game\n"),
    );
}

#[test]
fn with_the_variables_unset_or_empty_the_panel_opens() {
    if std::env::var_os(CHILD).is_some() {
        let from_panel = || PathBuf::from("/picked/in-the-panel");
        assert_eq!(
            pick_with(|| Ok(Some(vec![from_panel()]))),
            Ok(Some(vec![from_panel()]))
        );
        assert_eq!(
            pick_folder_with(|| Ok(Some(from_panel()))),
            Ok(Some(from_panel()))
        );
        return;
    }
    for variable in [PICK_FILES_ENV, PICK_FOLDER_ENV] {
        run_again(
            "with_the_variables_unset_or_empty_the_panel_opens",
            variable,
            Path::new(""),
        );
    }
}
