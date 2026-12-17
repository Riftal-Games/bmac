use std::cell::Cell;

use super::*;
use crate::google::auth::{AuthError, Refusal};
use crate::keychain::MemoryStore;

const TOKEN: &str = "fake-oauth-token-for-tests";

fn cookie<'a>(name: &'a str, domain: Option<&'a str>, value: &'a str) -> Cookie<'a> {
    Cookie {
        name,
        domain,
        value,
    }
}

fn picked(cookies: &[Cookie<'_>], host: &str) -> Option<String> {
    pick_token(cookies.iter().copied(), host).map(|token| token.expose().to_owned())
}

#[test]
fn picks_oauth_token_set_for_the_sign_in_host() {
    let cookies = [
        cookie("NID", Some("accounts.google.com"), "other"),
        cookie("oauth_token", Some("accounts.google.com"), TOKEN),
    ];
    assert_eq!(
        picked(&cookies, "accounts.google.com").as_deref(),
        Some(TOKEN)
    );
}

#[test]
fn picks_oauth_token_set_for_the_google_com_parent() {
    for domain in [".google.com", "google.com", "Google.COM"] {
        let cookies = [cookie("oauth_token", Some(domain), TOKEN)];
        assert_eq!(
            picked(&cookies, "accounts.google.com").as_deref(),
            Some(TOKEN),
            "{domain}"
        );
    }
}

#[test]
fn host_comparison_ignores_ascii_case_and_one_leading_dot() {
    let cookies = [cookie("oauth_token", Some(".ACCOUNTS.google.com"), TOKEN)];
    assert_eq!(
        picked(&cookies, "accounts.Google.com").as_deref(),
        Some(TOKEN)
    );
}

#[test]
fn ignores_oauth_token_of_other_hosts_and_parents() {
    for domain in [
        "evil.example",
        "accounts.google.com.evil.example",
        "mail.google.com",
        "le.com",
        "com",
        ".com",
        "oogle.com",
        "",
        ".",
    ] {
        let cookies = [cookie("oauth_token", Some(domain), TOKEN)];
        assert_eq!(picked(&cookies, "accounts.google.com"), None, "{domain}");
    }
}

#[test]
fn google_com_parent_is_accepted_only_for_a_google_com_host() {
    let cookies = [cookie("oauth_token", Some(".google.com"), TOKEN)];
    assert_eq!(picked(&cookies, "localhost"), None);
    assert_eq!(picked(&cookies, "notgoogle.com"), None);
    assert_eq!(picked(&cookies, "google.com").as_deref(), Some(TOKEN));
}

#[test]
fn ip_and_localhost_hosts_match_only_exactly() {
    let cookies = [cookie("oauth_token", Some("127.0.0.1"), TOKEN)];
    assert_eq!(picked(&cookies, "127.0.0.1").as_deref(), Some(TOKEN));
    assert_eq!(picked(&cookies, "127.0.0.2"), None);
    assert_eq!(picked(&cookies, "0.0.1"), None);
    let cookies = [cookie("oauth_token", Some("localhost"), TOKEN)];
    assert_eq!(picked(&cookies, "localhost").as_deref(), Some(TOKEN));
}

#[test]
fn no_cookie_an_empty_value_a_missing_domain_or_another_name_is_none() {
    assert_eq!(picked(&[], "accounts.google.com"), None);
    let cookies = [
        cookie("oauth_token", Some("accounts.google.com"), ""),
        cookie("oauth_token", None, TOKEN),
        cookie("user_id", Some("accounts.google.com"), "1"),
        cookie("OAUTH_TOKEN", Some("accounts.google.com"), TOKEN),
    ];
    assert_eq!(picked(&cookies, "accounts.google.com"), None);
}

#[test]
fn picked_token_prints_redacted() {
    let cookies = [cookie("oauth_token", Some("accounts.google.com"), TOKEN)];
    let token = pick_token(cookies.iter().copied(), "accounts.google.com").unwrap();
    assert!(!format!("{token} {token:?}").contains(TOKEN));
}

#[test]
fn host_of_the_production_page_is_accounts_google_com() {
    assert_eq!(
        host(&SignInPage::production().url).as_deref(),
        Some("accounts.google.com")
    );
}

#[test]
fn host_strips_port_user_info_path_and_case() {
    assert_eq!(
        host("http://LocalHost:8123/page").as_deref(),
        Some("localhost")
    );
    assert_eq!(
        host("http://user@127.0.0.1:9/").as_deref(),
        Some("127.0.0.1")
    );
    assert_eq!(host("http://[::1]:9/x").as_deref(), Some("[::1]"));
    assert_eq!(
        host("https://example.test?x=1").as_deref(),
        Some("example.test")
    );
    assert_eq!(host("about:blank"), None);
    assert_eq!(host("https:///path"), None);
}

#[test]
fn navigation_allows_https_and_about_frames_only() {
    let page = SignInPage::production();
    for url in [
        "https://accounts.google.com/x",
        "HTTPS://example.test/",
        "about:blank",
        "about:srcdoc",
    ] {
        assert!(page.allows_navigation(url), "{url}");
    }
    for url in [
        "http://accounts.google.com/",
        "data:text/html,https://x",
        "blob:https://accounts.google.com/1",
        "intent://x#Intent;end",
        "javascript:location='https://x'",
        "file:///etc/hosts",
        "about:config",
        "tauri://localhost/",
        "",
    ] {
        assert!(!page.allows_navigation(url), "{url}");
    }
}

#[test]
fn debug_override_origin_is_allowed_over_http_and_nothing_else_is() {
    let page = SignInPage {
        url: "http://localhost:8123/signin".to_owned(),
    };
    assert_eq!(
        page.allows_navigation("http://localhost:8123/done#close"),
        cfg!(debug_assertions)
    );
    assert!(!page.allows_navigation("http://localhost:8124/"));
    assert!(!page.allows_navigation("http://127.0.0.1:8123/"));
    assert!(page.allows_navigation("https://localhost:8123/"));
}

fn run(polls: Vec<Poll>, step: Duration) -> (Outcome, Vec<Duration>, usize) {
    let mut polls = polls.into_iter();
    let now = Cell::new(Duration::ZERO);
    let mut pauses = Vec::new();
    let mut count = 0;
    let outcome = wait_for_token(
        || {
            count += 1;
            polls.next().unwrap_or(Poll::Waiting)
        },
        |pause| {
            pauses.push(pause);
            now.set(now.get() + step.min(pause));
        },
        || now.get(),
    );
    (outcome, pauses, count)
}

#[test]
fn token_ends_the_wait() {
    let (outcome, pauses, _) = run(
        vec![Poll::Waiting, Poll::Token(Secret::new(TOKEN))],
        POLL_INTERVAL,
    );
    let Outcome::Token(token) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(token.expose(), TOKEN);
    assert_eq!(pauses, [POLL_INTERVAL]);
}

#[test]
fn closed_window_is_cancelled() {
    let (outcome, _, _) = run(vec![Poll::Waiting, Poll::Closed], POLL_INTERVAL);
    assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
}

#[test]
fn ten_minutes_without_the_cookie_times_out() {
    assert_eq!(TIMEOUT, Duration::from_secs(600));
    let (outcome, pauses, count) = run(Vec::new(), POLL_INTERVAL);
    assert!(matches!(outcome, Outcome::TimedOut), "{outcome:?}");
    assert_eq!(count, 601);
    assert!(pauses.iter().all(|pause| *pause <= POLL_INTERVAL));
}

#[test]
fn an_early_wake_polls_again_without_moving_the_deadline() {
    let (outcome, _, count) = run(Vec::new(), Duration::from_millis(250));
    assert!(matches!(outcome, Outcome::TimedOut), "{outcome:?}");
    assert_eq!(count, 2401);
}

#[test]
fn account_state_serialises_without_a_token_field() {
    let signed_in = AccountState::SignedIn {
        email: Some("player@example.test".to_owned()),
    };
    assert_eq!(
        serde_json::to_value(&signed_in).unwrap(),
        serde_json::json!({"state": "signed_in", "email": "player@example.test"})
    );
    assert_eq!(
        serde_json::to_value(AccountState::SignedIn { email: None }).unwrap(),
        serde_json::json!({"state": "signed_in"})
    );
    assert_eq!(
        serde_json::to_value(AccountState::SignedOut).unwrap(),
        serde_json::json!({"state": "signed_out"})
    );
}

#[test]
fn error_kinds_serialise_as_snake_case_names() {
    for (kind, name) in [
        (ErrorKind::Cancelled, "cancelled"),
        (ErrorKind::TimedOut, "timed_out"),
        (ErrorKind::Refused, "refused"),
        (ErrorKind::Network, "network"),
        (ErrorKind::Store, "store"),
        (ErrorKind::Window, "window"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), serde_json::json!(name));
    }
}

#[test]
fn auth_errors_map_to_kinds_without_their_details() {
    use crate::http::HttpError;
    assert_eq!(
        ErrorKind::from(&AuthError::Refused(Refusal::BadAuthentication)),
        ErrorKind::Refused
    );
    assert_eq!(
        ErrorKind::from(&AuthError::Missing("Token")),
        ErrorKind::Refused
    );
    assert_eq!(
        ErrorKind::from(&AuthError::Http(HttpError::Connect)),
        ErrorKind::Network
    );
    assert_eq!(
        ErrorKind::from(&AuthError::Store(crate::keychain::Error::UnknownStore)),
        ErrorKind::Store
    );
}

#[test]
fn state_reads_the_stored_email_and_never_the_token() {
    let store = MemoryStore::default();
    assert_eq!(state(&store), Ok(AccountState::SignedOut));
    store.set(Key::AccountToken, &Secret::new(TOKEN)).unwrap();
    assert_eq!(state(&store), Ok(AccountState::SignedIn { email: None }));
    store
        .set(Key::Email, &Secret::new("player@example.test"))
        .unwrap();
    assert_eq!(
        state(&store),
        Ok(AccountState::SignedIn {
            email: Some("player@example.test".to_owned())
        })
    );
}

#[test]
fn cancelled_and_timed_out_outcomes_complete_as_their_kinds_without_an_exchange() {
    let exchange = |_: &Secret| -> Result<String, AuthError> { panic!("no exchange expected") };
    assert_eq!(
        complete(Outcome::Cancelled, exchange),
        Err(ErrorKind::Cancelled)
    );
    assert_eq!(
        complete(Outcome::TimedOut, exchange),
        Err(ErrorKind::TimedOut)
    );
}

#[test]
fn failed_exchange_completes_as_its_kind() {
    let refused = |_: &Secret| Err(AuthError::Refused(Refusal::BadAuthentication));
    let outcome = Outcome::Token(Secret::new(TOKEN));
    assert_eq!(complete(outcome, refused), Err(ErrorKind::Refused));
}

// The mock is plain http, which only debug builds allow.
#[cfg(debug_assertions)]
#[test]
fn token_outcome_signs_in_and_returns_the_email() {
    use crate::endpoints::Google;
    use crate::google::auth::Client;
    use crate::http::Http;

    let mut server = mockito::Server::new();
    let body = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/google/auth_success.txt"
    ))
    .unwrap();
    let mock = server
        .mock("POST", "/auth")
        .match_body(mockito::Matcher::Regex(format!("Token={TOKEN}&")))
        .with_body(body)
        .create();
    let http = Http::new();
    let client = Client::new(&http, &Google { base: server.url() });
    let store = MemoryStore::default();
    let outcome = Outcome::Token(Secret::new(TOKEN));
    let account = complete(outcome, |token| {
        crate::google::sign_in(&client, &store, token)
    })
    .unwrap();
    mock.assert();
    assert_eq!(
        account,
        AccountState::SignedIn {
            email: Some("player@example.test".to_owned())
        }
    );
    assert_eq!(state(&store), Ok(account));
}
