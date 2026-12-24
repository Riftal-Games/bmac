//! The commands that import a game version the player already has, from its folder or its APK files, over
//! launcher-core's `version_import`, the same work as `bmac versions import`.

use std::path::PathBuf;

use launcher_core::endpoints::Google;
use launcher_core::http::Http;
use launcher_core::{paths, version_import};
use serde::Serialize;
use tauri::{State, WebviewWindow};

use crate::content::panel;
use crate::download::Downloads;
use crate::ipc::{self, ApkImportFailure, ErrorKind, Store, Tokens};

#[cfg(test)]
mod tests;

/// The version an import added, under the name the installed list gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Imported {
    name: String,
}

/// Opens the macOS open panel on the main window and imports the game version folder the player picks. `null` when they
/// cancel. The page gives no path and gets none.
///
/// Fails with `busy`, opening no panel, while the app downloads, deletes or imports a version. In turn it counts as
/// running from before the panel opens until the import ends, so meanwhile those three are `busy`.
#[tauri::command]
pub async fn versions_import(
    window: WebviewWindow,
    downloads: State<'_, Downloads>,
) -> Result<Option<Imported>, ErrorKind> {
    ipc::main_only(window.label())?;
    let data_dir = paths::data_dir().map_err(|_| ErrorKind::Disk)?;
    versions_import_from(data_dir, &downloads, move || panel::pick_folder(&window)).await
}

/// Takes the data folder and the panel as values so tests can use a temp folder and open no panel.
pub(crate) async fn versions_import_from(
    data_dir: PathBuf,
    downloads: &Downloads,
    pick: impl FnOnce() -> Result<Option<PathBuf>, ErrorKind> + Send + 'static,
) -> Result<Option<Imported>, ErrorKind> {
    import_picked(downloads, pick, move |folder| {
        Ok(version_import::import_folder(&data_dir, &folder)?)
    })
    .await
}

/// [`versions_import`] for the APK files of a version, a base and its splits, picked together. Installs them only once
/// Google Play has offered that version to the signed-in account (ADR-002, question 2), which launcher-core asks for as
/// a download does. Never accepts Google Play's terms: while Google asks for them it fails with `terms_not_accepted`.
///
/// Fails with an object, not a bare kind, as `missing_apk` names the file to add.
#[tauri::command]
pub async fn versions_import_apks(
    window: WebviewWindow,
    tokens: State<'_, Tokens>,
    downloads: State<'_, Downloads>,
) -> Result<Option<Imported>, ApkImportFailure> {
    ipc::main_only(window.label())?;
    let source = ApkImport {
        google: Google::from_env(),
        store: tokens.store().map_err(ErrorKind::from)?,
        data_dir: paths::data_dir().map_err(|_| ErrorKind::Disk)?,
    };
    versions_import_apks_from(source, &downloads, move || panel::pick_apks(&window)).await
}

/// What an APK import reads from the environment, taken as values so tests can use a mock server, the memory store and
/// a temp folder.
struct ApkImport {
    google: Google,
    store: Store,
    data_dir: PathBuf,
}

async fn versions_import_apks_from(
    ApkImport {
        google,
        store,
        data_dir,
    }: ApkImport,
    downloads: &Downloads,
    pick: impl FnOnce() -> Result<Option<Vec<PathBuf>>, ErrorKind> + Send + 'static,
) -> Result<Option<Imported>, ApkImportFailure> {
    import_picked(downloads, pick, move |apks| {
        let http = Http::new();
        Ok(version_import::import_apks(
            &http, &google, &*store, &data_dir, &apks,
        )?)
    })
    .await
}

/// Runs `import` on what `pick` gives, in the app's one place for version work.
async fn import_picked<P: 'static, E: From<ErrorKind> + Send + 'static>(
    downloads: &Downloads,
    pick: impl FnOnce() -> Result<Option<P>, ErrorKind> + Send + 'static,
    import: impl FnOnce(P) -> Result<String, E> + Send + 'static,
) -> Result<Option<Imported>, E> {
    let place = downloads.start_import()?;
    ipc::blocking(move || {
        // Held by the work itself, so it is free once the import ends, whatever becomes of the page that asked.
        let _place = place;
        let Some(picked) = pick()? else {
            return Ok(Ok(None));
        };
        Ok(import(picked).map(|name| Some(Imported { name })))
    })
    .await?
}
