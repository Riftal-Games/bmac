//! Tauri commands. Thin wrappers over `launcher-core`; no logic lives here.

mod download;
mod google;
mod ipc;

use launcher_core::compat::{self, Selection};
use launcher_core::endpoints::Endpoints;
use launcher_core::http::Http;
use launcher_core::versiondb::{self, RemoteVersion};
use tauri::WebviewWindow;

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
            Ok(())
        });

    // Each command is also declared in build.rs, so that only the capabilities' windows may call it.
    builder
        .manage(ipc::Tokens::from_env())
        .manage(download::Downloads::default())
        .invoke_handler(tauri::generate_handler![
            app_version,
            versions_remote,
            google::google_status,
            google::google_sign_in,
            google::google_sign_out,
            google::google_setup,
            google::google_accept_terms,
            download::versions_download,
            download::versions_download_cancel,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the bmac app");
}

#[cfg(test)]
mod tests;
