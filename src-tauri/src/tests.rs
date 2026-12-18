use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::endpoints::Endpoints;
use launcher_core::paths;
use serde_json::json;

use super::{versions_installed_from, versions_remote_from};
use crate::ipc::ErrorKind;

// Hand-written list in the upstream format, in file order (oldest first). Not copied from the versiondb repo.
const LIST: &str = concat!(
    r#"[[971906301,"1.19.63.01",0],[972107003,"1.21.70.03",0],[972107020,"1.21.70.20",1],"#,
    r#"[972107201,"1.21.72.01",0],[972108003,"1.21.80.3",0,972108099]]"#,
);
const LIST_PATH: &str = "/versions.arm64-v8a.json.min";

fn endpoints_at(base: String) -> Endpoints {
    Endpoints { versiondb: base }
}

fn serve_list() -> mockito::ServerGuard {
    let mut server = mockito::Server::new();
    server.mock("GET", LIST_PATH).with_body(LIST).create();
    server
}

#[test]
fn return_value_serialises_to_name_code_beta_runs_on_this_mac_objects() {
    let server = serve_list();
    let versions =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(server.url()), true))
            .unwrap();
    assert_eq!(
        serde_json::to_value(&versions).unwrap(),
        json!([
            {"name": "1.21.80.3", "code": 972108003, "beta": false, "runs_on_this_mac": false},
            {"name": "1.21.72.01", "code": 972107201, "beta": false, "runs_on_this_mac": true},
            {"name": "1.21.70.20", "code": 972107020, "beta": true, "runs_on_this_mac": true},
            {"name": "1.21.70.03", "code": 972107003, "beta": false, "runs_on_this_mac": true},
            {"name": "1.19.63.01", "code": 971906301, "beta": false, "runs_on_this_mac": false},
        ])
    );
}

#[test]
fn without_all_returns_only_releases_that_run_on_this_mac_newest_first() {
    let server = serve_list();
    let versions =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(server.url()), false))
            .unwrap();
    let names: Vec<&str> = versions.iter().map(|version| version.name()).collect();
    assert_eq!(names, ["1.21.72.01", "1.21.70.03"]);
}

#[test]
fn refused_connection_is_the_network_kind() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let base = format!("http://{addr}");
    let error =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(base), true)).unwrap_err();
    assert_eq!(error, ErrorKind::Network);
    assert_eq!(serde_json::to_value(error).unwrap(), json!("network"));
}

#[test]
fn malformed_list_is_the_unusable_kind_without_its_contents() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", LIST_PATH)
        .with_body(r#"[[1,"1.0",0],"leaky-body-text"]"#)
        .create();
    let error =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(server.url()), true))
            .unwrap_err();
    assert_eq!(serde_json::to_value(error).unwrap(), json!("unusable"));
}

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("bmac-app-installed-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A version folder as an extraction leaves it, with empty stand-ins for the two files the listing checks.
fn install(data_dir: &Path, name: &str) {
    let folder = paths::versions_dir(data_dir).join(name);
    let library = folder.join(GAME_LIBRARY);
    fs::create_dir_all(library.parent().unwrap()).unwrap();
    fs::write(&library, b"").unwrap();
    fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
}

#[test]
fn installed_versions_serialise_to_names_without_paths() {
    let data = scratch("names");
    install(&data, "1.21.9.0");
    install(&data, "1.21.72.01");
    let versions = tauri::async_runtime::block_on(versions_installed_from(data.clone())).unwrap();
    let value = serde_json::to_value(&versions).unwrap();
    assert_eq!(value, json!([{"name": "1.21.72.01"}, {"name": "1.21.9.0"}]));
    let text = value.to_string();
    assert!(!text.contains('/'), "a path reached the UI: {text}");
}

#[test]
fn nothing_installed_is_an_empty_list() {
    let data = scratch("empty");
    let versions = tauri::async_runtime::block_on(versions_installed_from(data)).unwrap();
    assert_eq!(serde_json::to_value(&versions).unwrap(), json!([]));
}

#[test]
fn an_unreadable_versions_folder_is_the_disk_kind() {
    let data = scratch("unreadable");
    install(&data, "1.21.72.01");
    let versions = paths::versions_dir(&data);
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o000)).unwrap();
    let result = tauri::async_runtime::block_on(versions_installed_from(data));
    fs::set_permissions(&versions, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        serde_json::to_value(result.unwrap_err()).unwrap(),
        json!("disk")
    );
}
