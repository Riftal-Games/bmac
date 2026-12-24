//! Tauri commands. Thin wrappers over `launcher-core`; no logic lives here.

mod content;
mod download;
mod game;
mod google;
mod ipc;
mod profiles;
mod version_import;

use launcher_core::compat::{self, Selection};
use std::path::PathBuf;

use launcher_core::endpoints::Endpoints;
use launcher_core::http::Http;
use launcher_core::installed::{self, InstalledVersion};
use launcher_core::paths;
use launcher_core::versiondb::{self, RemoteVersion};
use tauri::{State, WebviewWindow};

use crate::download::Downloads;

#[tauri::command]
fn app_version(window: WebviewWindow) -> Result<String, ipc::ErrorKind> {
    ipc::main_only(window.label())?;
    Ok(launcher_core::app_version().to_string())
}

/// The same list as `bmac versions remote --json`, with `all` as `--all`.
#[tauri::command]
async fn versions_remote(
    window: WebviewWindow,
    all: bool,
) -> Result<Vec<RemoteVersion>, ipc::ErrorKind> {
    ipc::main_only(window.label())?;
    versions_remote_from(Endpoints::from_env(), all).await
}

/// Takes the endpoints as a value so tests can point it at a local mock server.
async fn versions_remote_from(
    endpoints: Endpoints,
    all: bool,
) -> Result<Vec<RemoteVersion>, ipc::ErrorKind> {
    let selection = if all {
        Selection::All
    } else {
        Selection::ReleasesForThisMac
    };
    // The fetch blocks for up to a minute, so it runs on the blocking pool, never on the main thread.
    ipc::blocking(move || Ok(versiondb::fetch_remote(&Http::new(), &endpoints)?))
        .await
        .map(|versions| compat::select(versions, selection))
}

/// The same list as `bmac versions installed --json`: names only, newest first.
#[tauri::command]
async fn versions_installed(
    window: WebviewWindow,
) -> Result<Vec<InstalledVersion>, ipc::ErrorKind> {
    ipc::main_only(window.label())?;
    let data_dir = paths::data_dir().map_err(|_| ipc::ErrorKind::Disk)?;
    versions_installed_from(data_dir).await
}

/// Takes the data folder as a value so tests can point it at a temp folder.
async fn versions_installed_from(
    data_dir: PathBuf,
) -> Result<Vec<InstalledVersion>, ipc::ErrorKind> {
    ipc::blocking(move || installed::list(&data_dir).map_err(|_| ipc::ErrorKind::Disk)).await
}

/// Deletes the installed version `name`, as `bmac versions delete` does. Fails with `busy` while the app downloads,
/// imports or deletes any version, and no download or import starts until it is done. No game starts meanwhile either: a
/// `game_launch` waits for the delete to end, and the delete for a launch or a profile copy that is running. When
/// another bmac keeps the versions folder in use, it gives up with `busy` after 30 seconds.
///
/// After `disk` the version may be gone from the installed list, with some of its files left for the next delete.
#[tauri::command]
async fn versions_delete(
    window: WebviewWindow,
    downloads: State<'_, Downloads>,
    name: String,
) -> Result<(), ipc::ErrorKind> {
    ipc::main_only(window.label())?;
    let data_dir = paths::data_dir().map_err(|_| ipc::ErrorKind::Disk)?;
    versions_delete_from(data_dir, &downloads, name).await
}

/// Takes the data folder as a value so tests can point it at a temp folder.
async fn versions_delete_from(
    data_dir: PathBuf,
    downloads: &Downloads,
    name: String,
) -> Result<(), ipc::ErrorKind> {
    let place = downloads.start_delete()?;
    ipc::blocking(move || {
        // Held by the work itself, so it is free once the delete ends, whatever becomes of the page that asked.
        let _place = place;
        Ok(installed::delete(&data_dir, &name)?)
    })
    .await
}

pub fn run() {
    let builder = tauri::Builder::default();

    // The WebdriverIO plugins and their permissions exist only in E2E builds, so the
    // capability is added at runtime rather than listed in capabilities/.
    #[cfg(feature = "e2e")]
    let builder = builder
        .plugin(tauri_plugin_wdio::init())
        .plugin(tauri_plugin_wdio_webdriver::init())
        .setup(|app| {
            use tauri::Manager;
            app.add_capability(include_str!("../capabilities-e2e/wdio.json"))?;
            // WebKit draws no frames in a window that another one covers, so the specs would wait forever for
            // animations to end. Normal windows can't cover one that is always on top.
            app.get_webview_window("main")
                .ok_or("the main window is missing")?
                .set_always_on_top(true)?;
            Ok(())
        });

    // Each command is also declared in build.rs, so that only the capabilities' windows may call it.
    builder
        .manage(ipc::Tokens::from_env())
        .manage(Downloads::default())
        .manage(content::dropped::Dropped::default())
        .on_window_event(content::dropped::on_window_event)
        .invoke_handler(tauri::generate_handler![
            app_version,
            versions_remote,
            versions_installed,
            versions_delete,
            version_import::versions_import,
            version_import::versions_import_apks,
            google::google_status,
            google::google_sign_in,
            google::google_sign_out,
            google::google_setup,
            google::google_accept_terms,
            download::versions_download,
            download::versions_download_cancel,
            profiles::profiles_list,
            profiles::profiles_create,
            profiles::profiles_duplicate,
            profiles::profiles_rename,
            profiles::profiles_set_version,
            profiles::profiles_set_window,
            profiles::profiles_delete,
            game::game_check,
            game::game_launch,
            game::game_stop,
            content::content_worlds,
            content::content_packs,
            content::content_icon,
            content::content_import,
            content::content_import_dropped,
            content::content_delete,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the bmac app");
}

#[cfg(test)]
mod tests;
