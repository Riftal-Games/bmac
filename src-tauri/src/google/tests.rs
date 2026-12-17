use std::sync::mpsc;
use std::time::Duration;

use launcher_core::endpoints::Google;
use launcher_core::google::play::TermsConsent;
use launcher_core::google::proto::AndroidCheckinResponse;
use launcher_core::google::proto::play::{
    AcceptTosResponse, Payload, ResponseWrapper, TocResponse,
};
use launcher_core::google::signin::{AccountState, Outcome, POLL_INTERVAL, TIMEOUT};
use launcher_core::keychain::{self, Backend, Key, Secret};
use mockito::{Matcher, Mock, ServerGuard};
use prost::Message;
use serde_json::json;
use tauri::webview::cookie::Cookie;

use super::{Accepted, Terms, accept, finish, setup, wait, with_store};
use crate::ipc::{ErrorKind, Store, Tokens};

const TOKEN: &str = "fake-oauth-token-for-tests";

fn unreachable_google() -> Google {
    Google {
        base: "http://127.0.0.1:1".to_owned(),
    }
}

fn memory() -> Result<Store, keychain::Error> {
    Tokens::new(Ok(Backend::Memory)).store()
}

fn serialised<T: serde::Serialize>(result: Result<T, ErrorKind>) -> serde_json::Value {
    match result {
        Ok(value) => serde_json::to_value(value).unwrap(),
        Err(kind) => json!({ "error": kind }),
    }
}

#[test]
fn closed_window_and_timeout_reach_the_ui_as_cancelled_and_timed_out() {
    for (outcome, kind) in [
        (Outcome::Cancelled, "cancelled"),
        (Outcome::TimedOut, "timed_out"),
    ] {
        let result =
            tauri::async_runtime::block_on(finish(outcome, unreachable_google(), memory()));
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
        memory(),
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
    let network = tauri::async_runtime::block_on(finish(token(), unreachable_google(), memory()));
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
    let status = tauri::async_runtime::block_on(with_store(memory(), |store| {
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

const TERMS: &str = "<p>Fake Play terms for tests</p>";
const MARKETING: &str = "Fake marketing e-mail checkbox";
const SECRETS: [&str; 6] = [
    "fake-tos-token",
    "fake-market-auth",
    "fake-account-token",
    "fake-consistency",
    "feedface",
    "example.test",
];

fn toc_body(terms: bool) -> Vec<u8> {
    let toc = if terms {
        TocResponse {
            tos_content: Some(TERMS.to_owned()),
            tos_checkbox_text_marketing_emails: Some(MARKETING.to_owned()),
            tos_token: Some("fake-tos-token-for-tests".to_owned()),
            ..TocResponse::default()
        }
    } else {
        TocResponse::default()
    };
    ResponseWrapper {
        payload: Some(Payload {
            toc_response: Some(toc),
            ..Payload::default()
        }),
        ..ResponseWrapper::default()
    }
    .encode_to_vec()
}

/// A mock Google that answers check-in, auth, `userSettings` and `toc`, and a signed-in memory store. `accept`
/// counts every `acceptTos` request and expects none.
struct Play {
    server: ServerGuard,
    accept: Mock,
    store: Result<Store, keychain::Error>,
}

impl Play {
    fn serving(terms: bool) -> Self {
        let mut server = mockito::Server::new();
        server
            .mock("POST", "/auth")
            .with_body("Auth=fake-market-auth-for-tests\n")
            .create();
        let checkin = AndroidCheckinResponse {
            time_msec: Some(1),
            android_id: Some(0xfeed_face_cafe_beef),
            security_token: Some(7),
            device_data_version_info: Some("fake-consistency-for-tests".to_owned()),
        };
        server
            .mock("POST", "/checkin")
            .with_body(checkin.encode_to_vec())
            .create();
        server.mock("GET", "/fdfe/userSettings").create();
        server
            .mock("GET", "/fdfe/toc")
            .with_body(toc_body(terms))
            .create();
        let accept = server
            .mock("POST", Matcher::Regex("acceptTos".into()))
            .expect(0)
            .create();
        let store = memory();
        let signed_in = store.as_ref().unwrap();
        signed_in
            .set(
                Key::AccountToken,
                &Secret::new("fake-account-token-for-tests"),
            )
            .unwrap();
        signed_in
            .set(Key::Email, &Secret::new("player@example.test"))
            .unwrap();
        Self {
            server,
            accept,
            store,
        }
    }

    fn google(&self) -> Google {
        Google {
            base: self.server.url(),
        }
    }
}

fn no_secret_in(value: &serde_json::Value) {
    let text = value.to_string();
    for secret in SECRETS.iter().chain(&["http", "127.0.0.1", "cookie"]) {
        assert!(!text.contains(secret), "{secret:?} leaked in {text}");
    }
}

#[test]
fn terms_state_serialises_to_not_required_or_required_with_its_texts() {
    assert_eq!(
        serde_json::to_value(Terms::NotRequired).unwrap(),
        json!({ "state": "not_required" })
    );
    let required = Terms::Required {
        content: TERMS.to_owned(),
        marketing_checkbox_text: None,
    };
    assert_eq!(
        serde_json::to_value(required).unwrap(),
        json!({ "state": "required", "content": TERMS, "marketing_checkbox_text": null })
    );
    assert_eq!(
        serde_json::to_value([Accepted::Accepted, Accepted::NothingToAccept]).unwrap(),
        json!(["accepted", "nothing_to_accept"])
    );
}

#[test]
fn setup_returns_the_terms_google_asks_for_and_never_accepts_them() {
    let play = Play::serving(true);
    let terms = tauri::async_runtime::block_on(setup(play.google(), play.store.clone()));
    let value = serialised(terms);
    assert_eq!(
        value,
        json!({ "state": "required", "content": TERMS, "marketing_checkbox_text": MARKETING })
    );
    no_secret_in(&value);
    play.accept.assert();
}

#[test]
fn setup_while_signed_out_is_not_signed_in() {
    let play = Play::serving(false);
    let terms = tauri::async_runtime::block_on(setup(play.google(), memory()));
    assert_eq!(serialised(terms), json!({ "error": "not_signed_in" }));
    let broken =
        tauri::async_runtime::block_on(setup(play.google(), Err(keychain::Error::UnknownStore)));
    assert_eq!(serialised(broken), json!({ "error": "store" }));
    play.accept.assert();
}

#[test]
fn accept_sends_one_accept_tos_with_marketing_e_mails_declined() {
    let mut play = Play::serving(true);
    let accepted = play
        .server
        .mock("POST", "/fdfe/acceptTos")
        .match_body("toscme=false&tost=fake-tos-token-for-tests")
        .with_body(
            ResponseWrapper {
                payload: Some(Payload {
                    accept_tos_response: Some(AcceptTosResponse {}),
                    ..Payload::default()
                }),
                ..ResponseWrapper::default()
            }
            .encode_to_vec(),
        )
        .expect(1)
        .create();
    let store = play.store.clone();
    store
        .as_ref()
        .unwrap()
        .set(Key::AndroidId, &Secret::new("feedfacecafebeef"))
        .unwrap();
    let result = tauri::async_runtime::block_on(accept(
        play.google(),
        store,
        TERMS.to_owned(),
        TermsConsent::from_user_action,
    ));
    let value = serialised(result);
    assert_eq!(value, json!("accepted"));
    no_secret_in(&value);
    accepted.assert();
}

impl Play {
    /// Signed in and checked in, so the terms can be read without a check-in.
    fn checked_in(terms: bool) -> Self {
        let play = Self::serving(terms);
        play.store
            .as_ref()
            .unwrap()
            .set(Key::AndroidId, &Secret::new("feedfacecafebeef"))
            .unwrap();
        play
    }

    fn accept(&self, shown: &str) -> serde_json::Value {
        fn refuse() -> TermsConsent {
            panic!("a consent was made")
        }
        serialised(tauri::async_runtime::block_on(accept(
            self.google(),
            self.store.clone(),
            shown.to_owned(),
            refuse,
        )))
    }
}

#[test]
fn terms_other_than_the_shown_ones_are_terms_changed_and_nothing_is_sent() {
    let play = Play::checked_in(true);
    for shown in [
        "<p>Older fake terms</p>",
        "<p>Fake Play terms for tests</p> ",
        "",
    ] {
        assert_eq!(
            play.accept(shown),
            json!({ "error": "terms_changed" }),
            "{shown:?}"
        );
    }
    play.accept.assert();
}

#[test]
fn with_no_terms_asked_for_nothing_is_accepted_and_no_consent_is_made() {
    let play = Play::checked_in(false);
    assert_eq!(play.accept(TERMS), json!("nothing_to_accept"));
    play.accept.assert();
}

/// The app's sources, without their test files: only `google_accept_terms` may make a consent, and only
/// google.rs may accept terms.
#[test]
fn only_google_accept_terms_makes_a_terms_consent() {
    let google = include_str!("../google.rs");
    assert_eq!(google.matches("from_user_action").count(), 1);
    let command = google
        .split("pub async fn google_accept_terms")
        .nth(1)
        .and_then(|rest| rest.split("\n}\n").next())
        .unwrap();
    assert!(command.contains("TermsConsent::from_user_action;"));
    assert_eq!(google.matches("play::accept_shown_terms(").count(), 1);
    for other in [
        include_str!("../lib.rs"),
        include_str!("../ipc.rs"),
        include_str!("../download.rs"),
        include_str!("../main.rs"),
    ] {
        assert!(!other.contains("from_user_action"));
        assert!(!other.contains("accept_shown_terms") && !other.contains("TermsConsent"));
    }
}
