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

/// The files a content import lets the player choose, by extension.
const CONTENT_EXTENSIONS: [&str; 3] = ["mcworld", "mcpack", "mcaddon"];

/// What the player picked, or `None` when they cancelled.
type Picked<T> = Result<Option<T>, ErrorKind>;

/// Where a pick is made: a window, on which the panel opens, or a test's own. Blocks until the player has picked, so it
/// must not run on the main thread.
pub(crate) trait Panel {
    /// One or more files with one of `extensions`, which the panel calls `kind`.
    fn files(
        &self,
        kind: &'static str,
        extensions: &'static [&'static str],
    ) -> Picked<Vec<PathBuf>>;

    /// One folder and no file.
    fn folder(&self) -> Picked<PathBuf>;
}

impl Panel for WebviewWindow {
    fn files(
        &self,
        kind: &'static str,
        extensions: &'static [&'static str],
    ) -> Picked<Vec<PathBuf>> {
        let files = open(self, move |dialog| {
            dialog.add_filter(kind, extensions).pick_files()
        })?;
        Ok(files.map(|files| files.into_iter().map(PathBuf::from).collect()))
    }

    fn folder(&self) -> Picked<PathBuf> {
        let folder = open(self, AsyncFileDialog::pick_folder)?;
        Ok(folder.map(PathBuf::from))
    }
}

/// The worlds and packs the player picks, or `None` when they cancel.
pub(super) fn pick(panel: &impl Panel) -> Picked<Vec<PathBuf>> {
    pick_with(|| panel.files("Minecraft worlds and packs", &CONTENT_EXTENSIONS))
}

/// The APK files, one or more, the player picks, or `None` when they cancel.
pub(crate) fn pick_apks(panel: &impl Panel) -> Picked<Vec<PathBuf>> {
    pick_with(|| panel.files("APK files", &["apk"]))
}

/// The files `open` gives, unless a stand-in gives them.
fn pick_with(open: impl FnOnce() -> Picked<Vec<PathBuf>>) -> Picked<Vec<PathBuf>> {
    #[cfg(debug_assertions)]
    if let Some(picked) = stand_in::files() {
        return picked;
    }
    open()
}

/// The one folder the player picks, or `None` when they cancel.
pub(crate) fn pick_folder(panel: &impl Panel) -> Picked<PathBuf> {
    pick_folder_with(|| panel.folder())
}

/// The folder `open` gives, unless a stand-in gives it.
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
