//! The macOS open panel an import picks its files from. The backend opens it and keeps the paths it gives, so the
//! page neither sends nor receives one.
//!
//! Debug builds only: with `$BMAC_PICK_FILES` set to a text file's absolute path, a pick reads one absolute path per
//! line from that file and opens no panel; an empty file is a cancel. The file is read at each pick, so a test
//! can rewrite it while the app runs. A release build never looks at the variable.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use rfd::AsyncFileDialog;
use tauri::WebviewWindow;

use crate::ipc::ErrorKind;

#[cfg(test)]
mod tests;

/// Debug builds only: a text file listing the files a pick answers with.
pub const PICK_FILES_ENV: &str = "BMAC_PICK_FILES";

const ALLOW_OVERRIDE: bool = cfg!(debug_assertions);

/// The files the panel lets the player choose, by extension.
const EXTENSIONS: [&str; 3] = ["mcworld", "mcpack", "mcaddon"];

/// The files the player picks in a panel attached to `window`, or `None` when they cancel. Blocks until the panel
/// closes, so it must not run on the main thread.
pub fn pick(window: &WebviewWindow) -> Result<Option<Vec<PathBuf>>, ErrorKind> {
    pick_with(|| open(window))
}

/// [`pick`] with the panel passed in.
fn pick_with(
    open: impl FnOnce() -> Result<Option<Vec<PathBuf>>, ErrorKind>,
) -> Result<Option<Vec<PathBuf>>, ErrorKind> {
    pick_from(|| std::env::var_os(PICK_FILES_ENV), ALLOW_OVERRIDE, open)
}

/// [`pick_with`] with the variable's value passed in. An empty value counts as unset. Takes `allow_override` as a
/// value so that debug-build tests, the ones the gate runs, can check the release behaviour too.
fn pick_from(
    list_file: impl FnOnce() -> Option<OsString>,
    allow_override: bool,
    open: impl FnOnce() -> Result<Option<Vec<PathBuf>>, ErrorKind>,
) -> Result<Option<Vec<PathBuf>>, ErrorKind> {
    if allow_override && let Some(file) = list_file().filter(|file| !file.is_empty()) {
        return listed(Path::new(&file));
    }
    open()
}

/// The paths `file` lists, one per line, or `None` when it lists none. An override set wrong is `internal`: only a
/// developer can meet it.
fn listed(file: &Path) -> Result<Option<Vec<PathBuf>>, ErrorKind> {
    if !file.is_absolute() {
        return Err(ErrorKind::Internal);
    }
    let text = fs::read_to_string(file).map_err(|_| ErrorKind::Internal)?;
    let files: Vec<PathBuf> = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect();
    if files.iter().any(|file| !file.is_absolute()) {
        return Err(ErrorKind::Internal);
    }
    Ok((!files.is_empty()).then_some(files))
}

/// The panel is made on the main thread, as AppKit asks, and waited for on this one. rfd's async API opens it as a
/// sheet and returns at once; its blocking API would hold the main thread until the panel closes.
fn open(window: &WebviewWindow) -> Result<Option<Vec<PathBuf>>, ErrorKind> {
    let (opened, panel) = mpsc::channel();
    let parent = window.clone();
    window
        .run_on_main_thread(move || {
            let dialog = AsyncFileDialog::new()
                .set_parent(&parent)
                .set_can_create_directories(false)
                .add_filter("Minecraft worlds and packs", &EXTENSIONS);
            let _ = opened.send(dialog.pick_files());
        })
        .map_err(|_| ErrorKind::Internal)?;
    let panel = panel.recv().map_err(|_| ErrorKind::Internal)?;
    let files = tauri::async_runtime::block_on(panel);
    Ok(files.map(|files| files.into_iter().map(PathBuf::from).collect()))
}
