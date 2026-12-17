//! Runs `bmac google` against the in-memory token store.
//!
//! `BMAC_TOKEN_STORE` works only in debug builds, so these tests exist only there: in a release build the
//! binary would ignore it and use the real login keychain, which tests never touch.
#![cfg(debug_assertions)]

use std::process::{Command, Output};

fn bmac(store: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bmac"))
        .args(args)
        .env("BMAC_TOKEN_STORE", store)
        .output()
        .expect("run bmac")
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
