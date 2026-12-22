use std::cell::Cell;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(debug_assertions)]
use std::process::Command;

use super::pick_from;
#[cfg(debug_assertions)]
use super::{PICK_FILES_ENV, pick_with};
use crate::ipc::ErrorKind;

type Picked = Result<Option<Vec<PathBuf>>, ErrorKind>;

const FROM_PANEL: &str = "/picked/in-the-panel.mcworld";

fn paths(paths: &[&str]) -> Picked {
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

/// What a pick gives with the variable set to `value` where the override is allowed. Fails if it opens the panel.
fn overridden(value: &Path) -> Picked {
    pick_from(
        || Some(value.into()),
        true,
        || panic!("the panel opened despite the override"),
    )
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
fn where_it_is_not_allowed_the_override_is_never_read_and_the_panel_opens() {
    let opened = Cell::new(0);
    let picked = pick_from(
        || panic!("the variable was read"),
        false,
        || {
            opened.set(opened.get() + 1);
            paths(&[FROM_PANEL])
        },
    );
    assert_eq!(picked, paths(&[FROM_PANEL]));
    assert_eq!(opened.get(), 1);
}

#[test]
fn without_a_value_the_panel_opens() {
    for value in [None, Some(OsString::new())] {
        assert_eq!(pick_from(|| value, true, || Ok(None)), Ok(None));
    }
}

/// `std::env::set_var` is unsafe in edition 2024 and this crate forbids unsafe code, so this test runs itself again
/// as a child process with the variable set.
#[cfg(debug_assertions)]
#[test]
fn a_debug_build_picks_from_the_file_the_variable_names() {
    const CHILD: &str = "BMAC_APP_PANEL_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(
            pick_with(|| panic!("the panel opened despite the variable")),
            paths(&["/tmp/from-the-list.mcworld"])
        );
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "content::panel::tests::a_debug_build_picks_from_the_file_the_variable_names",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env(PICK_FILES_ENV, list("env", "/tmp/from-the-list.mcworld\n"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("1 passed"), "{stdout}\n{stderr}");
}
