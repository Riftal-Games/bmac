use launcher_core::endpoints::Endpoints;
use serde_json::json;

use super::versions_remote_from;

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
fn refused_connection_is_a_string_error_that_names_no_url() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let base = format!("http://{addr}");
    let error =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(base), true)).unwrap_err();
    assert_eq!(
        error,
        "could not download the version list: could not connect to the server"
    );
    for leak in [
        "http",
        "127.0.0.1",
        &addr.port().to_string(),
        "versions.arm64",
    ] {
        assert!(!error.contains(leak), "{leak:?} leaked in {error:?}");
    }
}

#[test]
fn malformed_list_is_a_string_error_without_its_contents() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", LIST_PATH)
        .with_body(r#"[[1,"1.0",0],"leaky-body-text"]"#)
        .create();
    let error =
        tauri::async_runtime::block_on(versions_remote_from(endpoints_at(server.url()), true))
            .unwrap_err();
    assert_eq!(error, "version list entry 1: not an array");
}
