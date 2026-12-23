//! The macOS open panel, for every command that asks the player for files or a folder. The backend opens it and keeps
//! the paths it gives, so the page neither sends nor receives one.
//!
//! In a debug build an environment variable can stand in for the panel, as [`stand_in`] describes.

use std::path::PathBuf;
use std::sync::mpsc;

use rfd::AsyncFileDialog;
use tauri::WebviewWindow;

use crate::ipc::ErrorKind;

#[cfg(debug_assertions)]
mod stand_in;
#[cfg(all(test, debug_assertions))]
mod tests;

/// The files the panel lets the player choose, by extension.
const EXTENSIONS: [&str; 3] = ["mcworld", "mcpack", "mcaddon"];

/// What the player picked, or `None` when they cancelled.
type Picked<T> = Result<Option<T>, ErrorKind>;

/// The files the player picks in a panel attached to `window`, or `None` when they cancel. Blocks until the panel
/// closes, so it must not run on the main thread.
pub(super) fn pick(window: &WebviewWindow) -> Picked<Vec<PathBuf>> {
    pick_with(|| {
        let files = open(window, |dialog| {
            dialog
                .add_filter("Minecraft worlds and packs", &EXTENSIONS)
                .pick_files()
        })?;
        Ok(files.map(|files| files.into_iter().map(PathBuf::from).collect()))
    })
}

/// [`pick`] with the panel passed in.
fn pick_with(open: impl FnOnce() -> Picked<Vec<PathBuf>>) -> Picked<Vec<PathBuf>> {
    #[cfg(debug_assertions)]
    if let Some(picked) = stand_in::files() {
        return picked;
    }
    open()
}

/// The folder the player picks in a panel attached to `window`, which lets them choose one folder and no file, or
/// `None` when they cancel. Blocks as [`pick`] does.
pub(crate) fn pick_folder(window: &WebviewWindow) -> Picked<PathBuf> {
    pick_folder_with(|| {
        let folder = open(window, AsyncFileDialog::pick_folder)?;
        Ok(folder.map(PathBuf::from))
    })
}

/// [`pick_folder`] with the panel passed in.
fn pick_folder_with(open: impl FnOnce() -> Picked<PathBuf>) -> Picked<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(picked) = stand_in::folder() {
        return picked;
    }
    open()
}

/// Opens the panel `choose` asks for as a sheet on `window` and blocks until it closes.
///
/// The panel is made on the main thread, as AppKit asks, and waited for on this one. rfd's async API opens it as a
/// sheet and returns at once; its blocking API would hold the main thread until the panel closes.
fn open<F: Future + Send + 'static>(
    window: &WebviewWindow,
    choose: impl FnOnce(AsyncFileDialog) -> F + Send + 'static,
) -> Result<F::Output, ErrorKind> {
    let (opened, panel) = mpsc::channel();
    let parent = window.clone();
    window
        .run_on_main_thread(move || {
            let dialog = AsyncFileDialog::new()
                .set_parent(&parent)
                .set_can_create_directories(false);
            let _ = opened.send(choose(dialog));
        })
        .map_err(|_| ErrorKind::Internal)?;
    let panel = panel.recv().map_err(|_| ErrorKind::Internal)?;
    Ok(tauri::async_runtime::block_on(panel))
}
