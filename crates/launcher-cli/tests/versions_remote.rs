//! Runs the `bmac` binary against a local mock versiondb.
//!
//! `BMAC_VERSIONDB_URL` works only in debug builds, so these tests exist only there: in a release build
//! the binary would ignore the mock and reach the real server.
#![cfg(debug_assertions)]

use std::process::{Command, Output};

// Hand-written list in the upstream format. Not copied from the versiondb repo.
const LIST: &str =
    r#"[[900000101,"1.0.1.1",0],[900000202,"1.0.2.2",1],[900000303,"1.0.3.3",0,900000399]]"#;
const LIST_PATH: &str = "/versions.arm64-v8a.json.min";

fn bmac(server: &mockito::Server, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(args)
        .env("BMAC_VERSIONDB_URL", server.url())
        .output()
        .expect("run bmac")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn versions_remote_prints_one_line_per_version() {
    let mut server = mockito::Server::new();
    let mock = server.mock("GET", LIST_PATH).with_body(LIST).create();
    let output = bmac(&server, &["versions", "remote"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        stdout(&output),
        "1.0.1.1\t900000101\trelease\n1.0.2.2\t900000202\tbeta\n1.0.3.3\t900000303\trelease\n"
    );
    mock.assert();
}

#[test]
fn versions_remote_json_prints_name_code_beta_objects() {
    let mut server = mockito::Server::new();
    server.mock("GET", LIST_PATH).with_body(LIST).create();
    let output = bmac(&server, &["versions", "remote", "--json"]);
    assert!(output.status.success(), "{output:?}");
    let printed: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        printed,
        serde_json::json!([
            { "name": "1.0.1.1", "code": 900000101, "beta": false },
            { "name": "1.0.2.2", "code": 900000202, "beta": true },
            { "name": "1.0.3.3", "code": 900000303, "beta": false },
        ])
    );
}

#[test]
fn versions_remote_fails_on_server_error_without_printing_the_url() {
    let mut server = mockito::Server::new();
    server.mock("GET", LIST_PATH).with_status(500).create();
    let output = bmac(&server, &["versions", "remote"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("HTTP 500"), "{stderr}");
    assert!(!stderr.contains(&server.url()), "URL leaked: {stderr}");
}

#[test]
fn versions_remote_fails_on_malformed_list() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", LIST_PATH)
        .with_body(r#"[[1,"1.0",0],[2]]"#)
        .create();
    let output = bmac(&server, &["versions", "remote", "--json"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("entry 1"), "{stderr}");
}

#[test]
fn versions_remote_fails_on_name_with_terminal_escape_without_printing_it() {
    let mut server = mockito::Server::new();
    let list = serde_json::json!([
        [900000101, "1.0.1.1", 0],
        [900000202, "1.0.2.2\u{1b}[31m\u{1b}]0;pwned\u{7}\nfake", 0],
    ])
    .to_string();
    server.mock("GET", LIST_PATH).with_body(list).create();
    for args in [
        &["versions", "remote"][..],
        &["versions", "remote", "--json"],
    ] {
        let output = bmac(&server, args);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(
            !output.stderr.contains(&0x1b),
            "escape on stderr: {output:?}"
        );
        assert!(!output.stderr.contains(&0x07), "BEL on stderr: {output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("entry 1"), "{stderr}");
        assert!(!stderr.contains("pwned"), "{stderr}");
    }
}

#[test]
fn version_command_still_prints_the_launcher_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_bmac"))
        .arg("version")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output).trim(), env!("CARGO_PKG_VERSION"));
}
