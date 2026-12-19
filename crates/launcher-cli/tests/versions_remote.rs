//! Runs the `bmac` binary against a local mock versiondb.
//!
//! `BMAC_VERSIONDB_URL` works only in debug builds, so these tests exist only there: in a release build
//! the binary would ignore the mock and reach the real server.
#![cfg(debug_assertions)]

use std::process::{Command, Output};

// Hand-written list in the upstream format, in file order (oldest first). Not copied from the versiondb repo.
const LIST: &str = concat!(
    r#"[[971906301,"1.19.63.01",0],[972107003,"1.21.70.03",0],[972107020,"1.21.70.20",1],"#,
    r#"[972107201,"1.21.72.01",0],[972108003,"1.21.80.3",0,972108099],[972108020,"1.21.80.20",1],"#,
    r#"[972600002,"1.26.0.2",0],[972607101,"1.26.71.1",0]]"#,
);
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
fn versions_remote_prints_only_releases_bmac_can_launch() {
    let mut server = mockito::Server::new();
    let mock = server.mock("GET", LIST_PATH).with_body(LIST).create();
    let output = bmac(&server, &["versions", "remote"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output), "1.26.71.1\t972607101\trelease\tin-range\n");
    mock.assert();
}

#[test]
fn versions_remote_all_marks_betas_and_versions_bmac_cannot_launch() {
    let mut server = mockito::Server::new();
    server.mock("GET", LIST_PATH).with_body(LIST).create();
    let output = bmac(&server, &["versions", "remote", "--all"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        stdout(&output),
        concat!(
            "1.26.71.1\t972607101\trelease\tin-range\n",
            "1.26.0.2\t972600002\trelease\tout-of-range\n",
            "1.21.80.20\t972108020\tbeta\tout-of-range\n",
            "1.21.80.3\t972108003\trelease\tout-of-range\n",
            "1.21.72.01\t972107201\trelease\tout-of-range\n",
            "1.21.70.20\t972107020\tbeta\tout-of-range\n",
            "1.21.70.03\t972107003\trelease\tout-of-range\n",
            "1.19.63.01\t971906301\trelease\tout-of-range\n",
        )
    );
}

#[test]
fn versions_remote_json_prints_releases_bmac_can_launch() {
    let mut server = mockito::Server::new();
    server.mock("GET", LIST_PATH).with_body(LIST).create();
    let output = bmac(&server, &["versions", "remote", "--json"]);
    assert!(output.status.success(), "{output:?}");
    let printed: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        printed,
        serde_json::json!([
            { "name": "1.26.71.1", "code": 972607101, "beta": false, "runs_on_this_mac": true },
        ])
    );
}

#[test]
fn versions_remote_json_all_prints_every_version_with_runs_on_this_mac() {
    let mut server = mockito::Server::new();
    server.mock("GET", LIST_PATH).with_body(LIST).create();
    let output = bmac(&server, &["versions", "remote", "--json", "--all"]);
    assert!(output.status.success(), "{output:?}");
    let printed: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        printed,
        serde_json::json!([
            { "name": "1.26.71.1", "code": 972607101, "beta": false, "runs_on_this_mac": true },
            { "name": "1.26.0.2", "code": 972600002, "beta": false, "runs_on_this_mac": false },
            { "name": "1.21.80.20", "code": 972108020, "beta": true, "runs_on_this_mac": false },
            { "name": "1.21.80.3", "code": 972108003, "beta": false, "runs_on_this_mac": false },
            { "name": "1.21.72.01", "code": 972107201, "beta": false, "runs_on_this_mac": false },
            { "name": "1.21.70.20", "code": 972107020, "beta": true, "runs_on_this_mac": false },
            { "name": "1.21.70.03", "code": 972107003, "beta": false, "runs_on_this_mac": false },
            { "name": "1.19.63.01", "code": 971906301, "beta": false, "runs_on_this_mac": false },
        ])
    );
}

#[test]
fn versions_remote_with_no_release_bmac_can_launch_prints_nothing_and_points_to_all() {
    let mut server = mockito::Server::new();
    server
        .mock("GET", LIST_PATH)
        .with_body(
            r#"[[972107201,"1.21.72.01",0],[972107020,"1.21.70.20",1],[972108003,"1.21.80.3",0]]"#,
        )
        .create();
    let output = bmac(&server, &["versions", "remote"]);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("--all"), "{stderr}");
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
        &["versions", "remote", "--all"],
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
fn versions_remote_help_says_the_flag_means_bmac_can_launch_it() {
    let output = Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(["versions", "remote", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let help = stdout(&output);
    assert!(help.contains("bmac can launch it"), "{help}");
    assert!(!help.contains("supported range"), "{help}");
    assert!(!help.contains("upstream supports"), "{help}");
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
