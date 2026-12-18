//! Profile commands over launcher-core's profile store, the same operations as `bmac profiles`. Each command
//! reads the data folder and passes it to a `*_from` function, which the tests call with a temp folder.

use std::path::PathBuf;

use launcher_core::paths;
use launcher_core::profiles::{self, Profile};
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

#[tauri::command]
pub async fn profiles_delete(window: WebviewWindow, id: String) -> Result<(), ErrorKind> {
    ipc::main_only(window.label())?;
    profiles_delete_from(data_dir()?, id).await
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

async fn profiles_delete_from(data_dir: PathBuf, id: String) -> Result<(), ErrorKind> {
    ipc::blocking(move || Ok(profiles::delete(&data_dir, &id)?)).await
}
