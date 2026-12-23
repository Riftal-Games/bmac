//! Profile commands over launcher-core's profile store, the same operations as `bmac profiles`. Each command
//! reads the data folder and passes it to a `*_from` function, which the tests call with a temp folder.

use std::path::PathBuf;

use launcher_core::paths;
use launcher_core::profiles::{self, BadWindowSize, Profile, WindowSize};
use serde::Deserialize;
use tauri::WebviewWindow;

use crate::ipc::{self, ErrorKind};

#[cfg(test)]
mod tests;

/// The same list as `bmac profiles list --json`, in creation order. The first call on a data folder writes the
/// default profile.
#[tauri::command]
pub async fn profiles_list(window: WebviewWindow) -> Result<Vec<Profile>, ErrorKind> {
    ipc::main_only(window.label())?;
    profiles_list_from(data_dir()?).await
}

/// `version` is `null` for a profile with no game version yet.
#[tauri::command]
pub async fn profiles_create(
    window: WebviewWindow,
    name: String,
    version: Option<String>,
) -> Result<Profile, ErrorKind> {
    ipc::main_only(window.label())?;
    profiles_create_from(data_dir()?, name, version).await
}

/// Copies the profile `id` with its worlds, packs and game options, as `bmac profiles duplicate` does, and resolves with
/// the new profile. A large one takes seconds, and no game starts meanwhile: a `game_launch` waits for the copy to end.
#[tauri::command]
pub async fn profiles_duplicate(window: WebviewWindow, id: String) -> Result<Profile, ErrorKind> {
    ipc::main_only(window.label())?;
    profiles_duplicate_from(data_dir()?, id).await
}

#[tauri::command]
pub async fn profiles_rename(
    window: WebviewWindow,
    id: String,
    name: String,
) -> Result<Profile, ErrorKind> {
    ipc::main_only(window.label())?;
    profiles_rename_from(data_dir()?, id, name).await
}

#[tauri::command]
pub async fn profiles_set_version(
    window: WebviewWindow,
    id: String,
    version: String,
) -> Result<Profile, ErrorKind> {
    ipc::main_only(window.label())?;
    profiles_set_version_from(data_dir()?, id, version).await
}

/// A window size as the UI sends it. Signed and wide, so that a negative or huge side is `bad_window_size` rather than
/// an argument Tauri cannot read.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Sides {
    width: i64,
    height: i64,
}

impl Sides {
    fn checked(self) -> Result<WindowSize, BadWindowSize> {
        let side = |points| u32::try_from(points).map_err(|_| BadWindowSize);
        WindowSize::new(side(self.width)?, side(self.height)?)
    }
}

/// `window` is the size the profile's game opens at, or `null` for the default. The UI names each argument as it is
/// named here, so the calling window is `caller`.
#[tauri::command]
pub async fn profiles_set_window(
    caller: WebviewWindow,
    id: String,
    window: Option<Sides>,
) -> Result<Profile, ErrorKind> {
    ipc::main_only(caller.label())?;
    profiles_set_window_from(data_dir()?, id, window).await
}

/// Deletes the profile `id`. Only `withData: true` also deletes its worlds, packs, logs and cache, for which there is no
/// undo and which is refused while a game runs. Without the argument, or with `null` or `false`, they stay on the disk.
#[tauri::command]
pub async fn profiles_delete(
    window: WebviewWindow,
    id: String,
    with_data: Option<bool>,
) -> Result<(), ErrorKind> {
    ipc::main_only(window.label())?;
    profiles_delete_from(data_dir()?, id, with_data).await
}

fn data_dir() -> Result<PathBuf, ErrorKind> {
    paths::data_dir().map_err(|_| ErrorKind::Disk)
}

async fn profiles_list_from(data_dir: PathBuf) -> Result<Vec<Profile>, ErrorKind> {
    ipc::blocking(move || Ok(profiles::list(&data_dir)?)).await
}

async fn profiles_create_from(
    data_dir: PathBuf,
    name: String,
    version: Option<String>,
) -> Result<Profile, ErrorKind> {
    ipc::blocking(move || Ok(profiles::create(&data_dir, &name, version.as_deref())?)).await
}

async fn profiles_duplicate_from(data_dir: PathBuf, id: String) -> Result<Profile, ErrorKind> {
    ipc::blocking(move || Ok(profiles::duplicate(&data_dir, &id)?)).await
}

async fn profiles_rename_from(
    data_dir: PathBuf,
    id: String,
    name: String,
) -> Result<Profile, ErrorKind> {
    ipc::blocking(move || Ok(profiles::rename(&data_dir, &id, &name)?)).await
}

async fn profiles_set_version_from(
    data_dir: PathBuf,
    id: String,
    version: String,
) -> Result<Profile, ErrorKind> {
    ipc::blocking(move || Ok(profiles::set_version(&data_dir, &id, &version)?)).await
}

async fn profiles_set_window_from(
    data_dir: PathBuf,
    id: String,
    window: Option<Sides>,
) -> Result<Profile, ErrorKind> {
    ipc::blocking(move || {
        let window = window.map(Sides::checked).transpose()?;
        Ok(profiles::set_window(&data_dir, &id, window)?)
    })
    .await
}

async fn profiles_delete_from(
    data_dir: PathBuf,
    id: String,
    with_data: Option<bool>,
) -> Result<(), ErrorKind> {
    ipc::blocking(move || {
        if with_data == Some(true) {
            Ok(profiles::delete_with_data(&data_dir, &id)?)
        } else {
            Ok(profiles::delete(&data_dir, &id)?)
        }
    })
    .await
}
