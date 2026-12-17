//! Tauri commands. Thin wrappers over `launcher-core`; no logic lives here.

mod google;

use launcher_core::compat::{self, Selection};
use launcher_core::endpoints::Endpoints;
use launcher_core::http::Http;
use launcher_core::versiondb::{self, RemoteVersion};

#[tauri::command]
fn app_version() -> String {
    launcher_core::app_version().to_string()
}

/// The same list as `bmac versions remote --json`, with `all` as `--all`.
#[tauri::command]
async fn versions_remote(all: bool) -> Result<Vec<RemoteVersion>, String> {
    versions_remote_from(Endpoints::from_env(), all).await
}

/// Takes the endpoints as a value so tests can point it at a local mock server.
async fn versions_remote_from(
    endpoints: Endpoints,
    all: bool,
) -> Result<Vec<RemoteVersion>, String> {
    let selection = if all {
        Selection::All
    } else {
        Selection::ReleasesForThisMac
    };
    // The fetch blocks for up to a minute, so it runs on the blocking pool, never on the main thread.
    tauri::async_runtime::spawn_blocking(move || versiondb::fetch_remote(&Http::new(), &endpoints))
        .await
        .map_err(|_| "the version list download stopped unexpectedly".to_owned())?
        .map(|versions| compat::select(versions, selection))
        .map_err(|error| error.to_string())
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

    builder
        .invoke_handler(tauri::generate_handler![
            app_version,
            versions_remote,
            google::google_status,
            google::google_sign_in,
            google::google_sign_out,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the bmac app");
}

#[cfg(test)]
mod tests;
