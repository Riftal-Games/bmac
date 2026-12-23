//! Content commands over launcher-core's content listing, import and delete, the same work as `bmac content`. Each
//! command reads the data folder and passes it to a `*_from` function, which the tests call with a temp folder.

use std::path::PathBuf;
use std::time::Instant;

use launcher_core::content::{self, ItemKind, PackKind};
use launcher_core::paths;
use serde::Serialize;
use tauri::{State, WebviewWindow};

use crate::ipc::{self, ErrorKind};

use self::dropped::Dropped;

pub mod dropped;
pub(crate) mod panel;
#[cfg(test)]
mod tests;

/// One world as the UI sees it: `bmac content worlds --json`'s fields under camelCase keys. Holds no path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    id: String,
    name: String,
    /// Unix seconds, or `null` for a world never saved.
    last_played: Option<i64>,
    has_icon: bool,
}

impl From<&content::World> for World {
    fn from(world: &content::World) -> Self {
        Self {
            id: world.id().to_owned(),
            name: world.name().to_owned(),
            last_played: world.last_played(),
            has_icon: world.has_icon(),
        }
    }
}

/// One pack as the UI sees it: `bmac content packs --json`'s fields but the uuid, under camelCase keys. Holds no path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    kind: PackKind,
    id: String,
    name: String,
    /// `null` when the pack's manifest gives none.
    version: Option<String>,
    has_icon: bool,
}

impl From<&content::Pack> for Pack {
    fn from(pack: &content::Pack) -> Self {
        Self {
            kind: pack.kind(),
            id: pack.id().to_owned(),
            name: pack.name().to_owned(),
            version: pack.version().map(str::to_owned),
            has_icon: pack.has_icon(),
        }
    }
}

/// What one import did. Holds no path and no file name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Import {
    /// Every world and pack added, in the order the files were picked or dropped.
    added: Vec<Added>,
    /// Why each file that could not be imported failed, in the same order.
    failures: Vec<ErrorKind>,
}

/// One world or pack an import added, under the id and name the listing for its kind gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Added {
    /// `world`, `resource_pack` or `behavior_pack`.
    kind: &'static str,
    id: String,
    name: String,
}

impl From<&content::Added> for Added {
    fn from(added: &content::Added) -> Self {
        Self {
            kind: added.kind().as_str(),
            id: added.id().to_owned(),
            name: added.name().to_owned(),
        }
    }
}

/// The same list as `bmac content worlds --json`, newest played first.
#[tauri::command]
pub async fn content_worlds(
    window: WebviewWindow,
    profile_id: String,
) -> Result<Vec<World>, ErrorKind> {
    ipc::main_only(window.label())?;
    content_worlds_from(data_dir()?, profile_id).await
}

/// The same list as `bmac content packs --json`, by name, resource packs and behavior packs together.
#[tauri::command]
pub async fn content_packs(
    window: WebviewWindow,
    profile_id: String,
) -> Result<Vec<Pack>, ErrorKind> {
    ipc::main_only(window.label())?;
    content_packs_from(data_dir()?, profile_id).await
}

/// The picture `bmac content icon` writes to a file, as a data URL, or `null` when it would print "no icon". `kind`
/// is `world`, `resource_pack` or `behavior_pack`; it is taken as a plain string so that any other is `unknown_item`
/// rather than Tauri's own argument error, which is not an [`ErrorKind`].
#[tauri::command]
pub async fn content_icon(
    window: WebviewWindow,
    profile_id: String,
    kind: String,
    id: String,
) -> Result<Option<String>, ErrorKind> {
    ipc::main_only(window.label())?;
    content_icon_from(data_dir()?, profile_id, kind, id).await
}

/// Opens the macOS open panel on the main window and imports each file the player picks, as `bmac content import`
/// does. `null` when they cancel. The page gives no path and gets none.
#[tauri::command]
pub async fn content_import(
    window: WebviewWindow,
    profile_id: String,
) -> Result<Option<Import>, ErrorKind> {
    ipc::main_only(window.label())?;
    let data_dir = data_dir()?;
    match ipc::blocking(move || panel::pick(&window)).await? {
        Some(files) => content_import_from(data_dir, profile_id, files)
            .await
            .map(Some),
        None => Ok(None),
    }
}

/// Imports each file last dropped on the main window, as `bmac content import` does. `null` when there is no drop, an
/// earlier call took it, or it is more than 30 seconds old. The page gives no path and gets none from this command.
#[tauri::command]
pub async fn content_import_dropped(
    window: WebviewWindow,
    dropped: State<'_, Dropped>,
    profile_id: String,
) -> Result<Option<Import>, ErrorKind> {
    ipc::main_only(window.label())?;
    content_import_dropped_from(data_dir()?, profile_id, &dropped, Instant::now()).await
}

/// Deletes one world or pack, as `bmac content delete` does. There is no undo, and bmac does not ask first: the page
/// does. The three names go to launcher-core as they came. `kind` is a plain string for [`content_icon`]'s reason.
#[tauri::command]
pub async fn content_delete(
    window: WebviewWindow,
    profile_id: String,
    kind: String,
    id: String,
) -> Result<(), ErrorKind> {
    ipc::main_only(window.label())?;
    content_delete_from(data_dir()?, profile_id, kind, id).await
}

fn data_dir() -> Result<PathBuf, ErrorKind> {
    paths::data_dir().map_err(|_| ErrorKind::Disk)
}

async fn content_worlds_from(
    data_dir: PathBuf,
    profile_id: String,
) -> Result<Vec<World>, ErrorKind> {
    ipc::blocking(move || {
        let worlds = content::worlds(&data_dir, &profile_id)?;
        Ok(worlds.iter().map(World::from).collect())
    })
    .await
}

async fn content_packs_from(data_dir: PathBuf, profile_id: String) -> Result<Vec<Pack>, ErrorKind> {
    ipc::blocking(move || {
        let packs = content::packs(&data_dir, &profile_id)?;
        Ok(packs.iter().map(Pack::from).collect())
    })
    .await
}

async fn content_icon_from(
    data_dir: PathBuf,
    profile_id: String,
    kind: String,
    id: String,
) -> Result<Option<String>, ErrorKind> {
    let kind = ItemKind::parse(&kind).ok_or(ErrorKind::UnknownItem)?;
    ipc::blocking(move || {
        let icon = content::icon(&data_dir, &profile_id, kind, &id)?;
        Ok(icon.map(|icon| icon.data_url()))
    })
    .await
}

/// Imports `files` one after another. One that fails adds its kind to the failures and the rest still go in.
async fn content_import_from(
    data_dir: PathBuf,
    profile_id: String,
    files: Vec<PathBuf>,
) -> Result<Import, ErrorKind> {
    ipc::blocking(move || {
        let mut import = Import::default();
        for file in &files {
            match content::import(&data_dir, &profile_id, file) {
                Ok(imported) => import
                    .added
                    .extend(imported.added().iter().map(Added::from)),
                Err(error) => import.failures.push(error.into()),
            }
        }
        Ok(import)
    })
    .await
}

/// Takes the time as a value so tests need not wait for a drop to grow old.
async fn content_import_dropped_from(
    data_dir: PathBuf,
    profile_id: String,
    dropped: &Dropped,
    now: Instant,
) -> Result<Option<Import>, ErrorKind> {
    match dropped.take(now) {
        Some(files) => content_import_from(data_dir, profile_id, files)
            .await
            .map(Some),
        None => Ok(None),
    }
}

async fn content_delete_from(
    data_dir: PathBuf,
    profile_id: String,
    kind: String,
    id: String,
) -> Result<(), ErrorKind> {
    let kind = ItemKind::parse(&kind).ok_or(ErrorKind::UnknownItem)?;
    ipc::blocking(move || Ok(content::delete(&data_dir, &profile_id, kind, &id)?)).await
}
