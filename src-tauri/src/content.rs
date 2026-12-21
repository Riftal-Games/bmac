//! Content commands over launcher-core's content listing, the same lists as `bmac content`. Each command reads the
//! data folder and passes it to a `*_from` function, which the tests call with a temp folder.

use std::path::PathBuf;

use launcher_core::content;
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

/// The same list as `bmac content worlds --json`, newest played first.
#[tauri::command]
pub async fn content_worlds(
    window: WebviewWindow,
    profile_id: String,
) -> Result<Vec<World>, ErrorKind> {
    ipc::main_only(window.label())?;
    content_worlds_from(data_dir()?, profile_id).await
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
