use std::sync::mpsc;
use std::time::Duration;

use launcher_core::endpoints::Google;
use launcher_core::google::signin::{AccountState, ErrorKind, Outcome, POLL_INTERVAL, TIMEOUT};
use launcher_core::keychain::{self, Backend, Secret};
use serde_json::json;
use tauri::webview::cookie::Cookie;

use super::{finish, wait, with_store};

const TOKEN: &str = "fake-oauth-token-for-tests";

fn unreachable_google() -> Google {
    Google {
        base: "http://127.0.0.1:1".to_owned(),
    }
}

fn serialised(result: Result<AccountState, ErrorKind>) -> serde_json::Value {
    match result {
        Ok(state) => serde_json::to_value(state).unwrap(),
        Err(kind) => json!({ "error": kind }),
    }
}

#[test]
fn closed_window_and_timeout_reach_the_ui_as_cancelled_and_timed_out() {
    for (outcome, kind) in [
        (Outcome::Cancelled, "cancelled"),
        (Outcome::TimedOut, "timed_out"),
    ] {
        let result = tauri::async_runtime::block_on(finish(
            outcome,
            unreachable_google(),
            Ok(Backend::Memory),
        ));
        assert_eq!(serialised(result), json!({ "error": kind }));
    }
}

#[test]
fn signed_in_result_serialises_to_state_and_email_with_no_token_field() {
    let mut server = mockito::Server::new();
    server
        .mock("POST", "/auth")
        .with_body("Token=fake-account-token-for-tests\nEmail=player@example.test\n")
        .create();
    let result = tauri::async_runtime::block_on(finish(
        Outcome::Token(Secret::new(TOKEN)),
        Google { base: server.url() },
        Ok(Backend::Memory),
    ));
    let value = serialised(result);
    assert_eq!(
        value,
        json!({ "state": "signed_in", "email": "player@example.test" })
    );
    let text = value.to_string();
    assert!(!text.contains("token") && !text.contains("fake-"), "{text}");
}

#[test]
fn unreachable_google_is_a_network_error_and_no_store_is_a_store_error() {
    let token = || Outcome::Token(Secret::new(TOKEN));
    let network =
        tauri::async_runtime::block_on(finish(token(), unreachable_google(), Ok(Backend::Memory)));
    assert_eq!(network, Err(ErrorKind::Network));
    let store = tauri::async_runtime::block_on(finish(
        token(),
        unreachable_google(),
        Err(keychain::Error::UnknownStore),
    ));
    assert_eq!(store, Err(ErrorKind::Store));
}

#[test]
fn status_and_sign_out_wrap_the_store() {
    let status = tauri::async_runtime::block_on(with_store(Ok(Backend::Memory), |store| {
        launcher_core::google::signin::state(store)
    }));
    assert_eq!(serialised(status), json!({ "state": "signed_out" }));
    let broken =
        tauri::async_runtime::block_on(with_store(Err(keychain::Error::UnknownStore), |_| {
            Ok(AccountState::SignedOut)
        }));
    assert_eq!(serialised(broken), json!({ "error": "store" }));
}

/// A clock already past the timeout: if a gone window were not a cancel, the wait would end at once as
/// `TimedOut` instead of hanging for ten real minutes.
#[test]
fn window_gone_before_a_poll_is_cancelled() {
    let (_wake, woken) = mpsc::channel();
    let outcome = wait("accounts.google.com", &woken, || None, || TIMEOUT);
    assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
}

#[test]
fn a_cookie_store_error_is_retried_and_a_parent_domain_token_ends_the_wait() {
    let (wake, woken) = mpsc::channel();
    wake.send(()).unwrap();
    let mut answers = vec![
        Ok(vec![
            Cookie::build(("oauth_token", "elsewhere"))
                .domain("evil.example")
                .build(),
            Cookie::build(("oauth_token", TOKEN))
                .domain(".google.com")
                .build(),
        ]),
        Err(tauri::Error::FailedToReceiveMessage),
    ];
    let mut now = Duration::ZERO;
    let clock = move || {
        now += POLL_INTERVAL;
        now
    };
    let outcome = wait("accounts.google.com", &woken, || answers.pop(), clock);
    let Outcome::Token(token) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(token.expose(), TOKEN);
}
