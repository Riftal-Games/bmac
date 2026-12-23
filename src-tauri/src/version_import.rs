//! The command that imports a game version the player already has, over launcher-core's `version_import`, the same work
//! as `bmac versions import`.

use std::path::PathBuf;

use launcher_core::{paths, version_import};
use serde::Serialize;
use tauri::{State, WebviewWindow};

use crate::content::panel;
use crate::download::Downloads;
use crate::ipc::{self, ErrorKind};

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
    let place = downloads.start_import()?;
    ipc::blocking(move || {
        // Held by the work itself, so it is free once the import ends, whatever becomes of the page that asked.
        let _place = place;
        let Some(folder) = pick()? else {
            return Ok(None);
        };
        let name = version_import::import_folder(&data_dir, &folder)?;
        Ok(Some(Imported { name }))
    })
    .await
}
