//! Runs `bmac google` against the in-memory token store and a mock Google.
//!
//! `BMAC_TOKEN_STORE` and `BMAC_GOOGLE_BASE_URL` work only in debug builds, so these tests exist only there: in a
//! release build the binary would ignore them and use the real login keychain and Google, which tests never
//! touch.
#![cfg(debug_assertions)]

use std::io::Write;
use std::process::{Command, Output, Stdio};

const OAUTH_TOKEN: &str = "fake-oauth-token-for-tests";

fn bmac(store: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(args)
        .env("BMAC_TOKEN_STORE", store)
        .output()
        .expect("run bmac")
}

/// Runs `bmac google sign-in --oauth-token-stdin` with `stdin` piped in and Google at `server`.
fn sign_in(server: &mockito::ServerGuard, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(["google", "sign-in"])
        .args(args)
        .env("BMAC_TOKEN_STORE", "memory")
        .env("BMAC_GOOGLE_BASE_URL", server.url())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run bmac");
    // bmac may exit before reading stdin, for example on --help; the pipe then breaks and that is fine.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

fn assert_no_leak(output: &Output, server: &mockito::ServerGuard) {
    let all = format!("{}{}", text(&output.stdout), text(&output.stderr));
    for secret in [OAUTH_TOKEN, "fake-account-token", &server.url()] {
        assert!(!all.contains(secret), "{secret:?} leaked: {all}");
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn status_prints_not_signed_in_with_an_empty_store() {
    let output = bmac("memory", &["google", "status"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(text(&output.stdout), "not signed in\n");
}

#[test]
fn setup_without_an_account_prints_not_signed_in_and_fails() {
    let server = mockito::Server::new();
    let output = Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(["google", "setup"])
        .env("BMAC_TOKEN_STORE", "memory")
        .env("BMAC_GOOGLE_BASE_URL", server.url())
        .output()
        .expect("run bmac");
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(text(&output.stderr), "bmac: not signed in\n");
}

#[test]
fn sign_out_with_nothing_stored_succeeds() {
    let output = bmac("memory", &["google", "sign-out"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(text(&output.stdout), "nothing to delete\n");
}

#[test]
fn unknown_store_fails_without_falling_back_to_the_keychain() {
    for args in [["google", "status"], ["google", "sign-out"]] {
        let output = bmac("keychain-please", &args);
        assert!(!output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert_eq!(
            text(&output.stderr),
            "bmac: BMAC_TOKEN_STORE must be \"memory\" or unset\n"
        );
    }
}

#[test]
fn sign_in_reads_the_token_from_stdin_and_prints_the_account() {
    let mut server = mockito::Server::new();
    let mock = server
        .mock("POST", "/auth")
        .match_body(mockito::Matcher::Regex(format!("&Token={OAUTH_TOKEN}&")))
        // Google ends lines with CRLF; the e-mail must come out without the CR.
        .with_body("Token=fake-account-token-for-tests\r\nEmail=player@example.test\r\n")
        .create();
    let output = sign_in(
        &server,
        &["--oauth-token-stdin"],
        &format!("{OAUTH_TOKEN}\n"),
    );
    mock.assert();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(text(&output.stdout), "signed in as player@example.test\n");
    assert_no_leak(&output, &server);
}

#[test]
fn sign_in_refused_prints_only_the_error_kind() {
    let mut server = mockito::Server::new();
    server
        .mock("POST", "/auth")
        .with_status(403)
        .with_body("Error=BadAuthentication\n")
        .create();
    let output = sign_in(&server, &["--oauth-token-stdin"], OAUTH_TOKEN);
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        text(&output.stderr),
        "bmac: Google refused the sign-in: bad authentication\n"
    );
    assert_no_leak(&output, &server);
}

#[test]
fn sign_in_takes_no_token_from_argv_and_never_echoes_one() {
    let mut server = mockito::Server::new();
    let mock = server.mock("POST", "/auth").expect(0).create();
    let as_value = format!("--oauth-token-stdin={OAUTH_TOKEN}");
    for args in [&[OAUTH_TOKEN][..], &[as_value.as_str()]] {
        let output = sign_in(&server, args, "");
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert_eq!(
            text(&output.stderr),
            "bmac: the token is read from stdin only: bmac google sign-in --oauth-token-stdin\n"
        );
        assert_no_leak(&output, &server);
    }
    mock.assert();
}

#[test]
fn sign_in_help_still_prints() {
    let server = mockito::Server::new();
    let output = sign_in(&server, &["--help"], "");
    assert!(output.status.success(), "{output:?}");
    assert!(
        text(&output.stdout).contains("--oauth-token-stdin"),
        "{output:?}"
    );
}

#[test]
fn sign_in_fails_on_an_empty_stdin() {
    let mut server = mockito::Server::new();
    let mock = server.mock("POST", "/auth").expect(0).create();
    let empty = sign_in(&server, &["--oauth-token-stdin"], " \n");
    assert!(!empty.status.success(), "{empty:?}");
    assert_eq!(text(&empty.stderr), "bmac: no token on stdin\n");
    mock.assert();
}
