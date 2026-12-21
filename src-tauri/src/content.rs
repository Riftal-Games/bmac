//! Content commands over launcher-core's content listing, the same reads as `bmac content`. Each command reads the
//! data folder and passes it to a `*_from` function, which the tests call with a temp folder.

use std::path::PathBuf;

use launcher_core::content::{self, ItemKind, PackKind};
use launcher_core::paths;
use serde::Serialize;
use tauri::WebviewWindow;

use crate::ipc::{self, ErrorKind};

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
