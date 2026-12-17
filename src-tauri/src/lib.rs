//! Tauri commands. Thin wrappers over `launcher-core`; no logic lives here.

#[tauri::command]
fn app_version() -> String {
    launcher_core::app_version().to_string()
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
        .invoke_handler(tauri::generate_handler![app_version])
        .run(tauri::generate_context!())
        .expect("error while running the bmac app");
}
