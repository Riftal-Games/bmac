/// Every command in `generate_handler!`. Declaring them makes Tauri check each call against the capabilities,
/// which grant them to the main window only.
const COMMANDS: &[&str] = &[
    "app_version",
    "versions_remote",
    "versions_installed",
    "versions_delete",
    "versions_import",
    "versions_import_apks",
    "google_status",
    "google_sign_in",
    "google_sign_out",
    "google_setup",
    "google_accept_terms",
    "versions_download",
    "versions_download_cancel",
    "profiles_list",
    "profiles_create",
    "profiles_duplicate",
    "profiles_rename",
    "profiles_set_version",
    "profiles_set_window",
    "profiles_delete",
    "game_check",
    "game_launch",
    "game_stop",
    "content_worlds",
    "content_packs",
    "content_icon",
    "content_import",
    "content_import_dropped",
    "content_delete",
];

fn main() {
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}
