use mockito::{Matcher, Server, ServerGuard};

use super::*;
use crate::keychain::MemoryStore;

const OAUTH_TOKEN: &str = "fake-oauth-token-for-tests";
const ACCOUNT_TOKEN: &str = "fake-account-token-for-tests";
const EMAIL: &str = "player@example.test";

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/google/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

fn google(server: &ServerGuard) -> Google {
    Google { base: server.url() }
}

fn serve(status: usize, body: &str) -> ServerGuard {
    let mut server = Server::new();
    server
        .mock("POST", "/auth")
        .with_status(status)
        .with_body(body)
        .create();
    server
}

fn sign_in_with(server: &ServerGuard, store: &MemoryStore) -> Result<String, AuthError> {
    let http = Http::new();
    sign_in(
        &Client::new(&http, &google(server)),
        store,
        &Secret::new(OAUTH_TOKEN),
    )
}

fn assert_no_leak(text: &str, server: &ServerGuard) {
    for secret in [
        OAUTH_TOKEN,
        ACCOUNT_TOKEN,
        "fake-ac2dm-auth",
        EMAIL,
        "fake-reason",
        &server.url(),
    ] {
        assert!(!text.contains(secret), "{secret:?} leaked: {text}");
    }
}

#[test]
fn sign_in_sends_upstreams_fields_and_headers_and_stores_the_account_token() {
    let mut server = Server::new();
    let expected_body = concat!(
        "accountType=HOSTED_OR_GOOGLE&Token=fake-oauth-token-for-tests&ACCESS_TOKEN=1&add_account=1",
        "&has_permission=1&service=ac2dm&source=android&app=com.google.android.gsf&device_country=us",
        "&lang=en_US&sdk_version=36&client_sig=38918a453d07199354f8b19af05ec6562ced5788",
        "&system_partition=1&droidguard_results=null",
    );
    let mock = server
        .mock("POST", "/auth")
        .match_header("user-agent", "GoogleAuth/1.4 (desktop DSKTOP); gzip")
        .match_header("app", "com.google.android.gsf")
        .match_header("content-type", "application/x-www-form-urlencoded")
        .match_header("device", Matcher::Missing)
        .match_body(expected_body)
        .with_body(fixture("auth_success.txt"))
        .create();
    let store = MemoryStore::default();
    let email = sign_in_with(&server, &store).unwrap();
    mock.assert();
    assert_eq!(email, EMAIL);
    let stored = store.get(Key::AccountToken).unwrap().unwrap();
    assert_eq!(stored.expose(), ACCOUNT_TOKEN);
}

#[test]
fn exchange_drops_a_bare_carriage_return_at_the_end() {
    let server = serve(200, &format!("Token={ACCOUNT_TOKEN}\nEmail={EMAIL}\r"));
    let http = Http::new();
    let account = Client::new(&http, &google(&server))
        .exchange(&Secret::new(OAUTH_TOKEN))
        .unwrap();
    assert_eq!(account.email, EMAIL);
}

#[test]
fn account_debug_shows_neither_e_mail_nor_token() {
    let account = Account {
        email: EMAIL.to_owned(),
        token: Secret::new(ACCOUNT_TOKEN),
    };
    assert_eq!(format!("{account:?}"), "Account(<redacted>)");
}

#[test]
fn refusals_and_bad_answers_are_fixed_categories_and_store_nothing() {
    let cases = [
        (
            403,
            fixture("auth_bad_authentication.txt"),
            AuthError::Refused(Refusal::BadAuthentication),
        ),
        (
            400,
            fixture("auth_missing_droidguard.txt"),
            AuthError::Refused(Refusal::MissingDroidguard),
        ),
        (
            400,
            "Error=fake-reason\n".to_owned(),
            AuthError::Refused(Refusal::Other),
        ),
        (
            200,
            fixture("auth_missing_token.txt"),
            AuthError::Missing("Token"),
        ),
        (
            403,
            fixture("auth_forbidden.html"),
            AuthError::Http(HttpError::Status(403)),
        ),
    ];
    for (status, body, expected) in cases {
        let server = serve(status, &body);
        let store = MemoryStore::default();
        let error = sign_in_with(&server, &store).unwrap_err();
        assert_eq!(error, expected, "for {body:?}");
        assert_no_leak(&format!("{error} {error:?}"), &server);
        assert!(!keychain::signed_in(&store).unwrap());
    }
}

#[test]
fn service_token_is_reused_before_expiry_and_refetched_after() {
    let mut server = Server::new();
    let mock = server
        .mock("POST", "/auth")
        .match_header("app", "com.android.vending")
        .match_body(concat!(
            "accountType=HOSTED_OR_GOOGLE&Token=fake-account-token-for-tests",
            "&Email=player%40example.test&check_email=1&has_permission=1&service=androidmarket",
            "&source=android&app=com.android.vending&device_country=us&lang=en_US&sdk_version=36",
            "&client_sig=38918a453d07199354f8b19af05ec6562ced5788&system_partition=1",
            "&droidguard_results=null",
        ))
        .with_body(fixture("service_token.txt"))
        .expect(2)
        .create();
    let http = Http::new();
    let client = Client::new(&http, &google(&server));
    let account = Account {
        email: EMAIL.to_owned(),
        token: Secret::new(ACCOUNT_TOKEN),
    };
    let tokens = ServiceTokens::default();
    let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let get = |offset: u64| {
        let now = start + Duration::from_secs(offset);
        tokens
            .get_at(&client, &account, Service::AndroidMarket, now)
            .unwrap()
    };
    assert_eq!(get(0).expose(), "fake-androidmarket-auth-for-tests");
    assert_eq!(get(3599).expose(), "fake-androidmarket-auth-for-tests");
    get(3600);
    mock.assert();
    assert!(!format!("{tokens:?}").contains("fake-androidmarket-auth"));
}

#[test]
fn service_token_lifetime_defaults_to_and_is_capped_at_fourteen_days() {
    let now = SystemTime::UNIX_EPOCH;
    for body in [
        "Auth=a\n",
        "Auth=a\nExpires=99999999999\n",
        "Auth=a\nExpires=soon\n",
    ] {
        let server = serve(200, body);
        let http = Http::new();
        let account = Account {
            email: EMAIL.to_owned(),
            token: Secret::new(ACCOUNT_TOKEN),
        };
        let token = Client::new(&http, &google(&server))
            .service_token_at(&account, Service::Ac2dm, now)
            .unwrap();
        assert_eq!(token.expires, now + MAX_LIFETIME, "for {body:?}");
    }
}
