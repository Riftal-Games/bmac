use std::collections::BTreeSet;

use prost::Message;
use prost::encoding::{WireType, encode_key, encode_varint};

use super::*;

pub const TERMS: &str = "<p>Fake Play terms for tests</p>";
/// `shasum -a 256` of [`TERMS`], worked out apart from bmac's code.
pub const TERMS_SHA256: &str = "b4b1c245204c0252959ae1cba867d48f30bd2c3b83c25048f6e431976ea24d41";
pub const MARKETING: &str = "Fake marketing opt-in for tests";
pub const TOS_TOKEN: &str = "fake-tos-token-for-tests";
pub const COOKIE_1: &str = "fake-toc-cookie-1-for-tests";
pub const COOKIE_2: &str = "fake-toc-cookie-2-for-tests";
pub const CONFIG_TOKEN: &str = "fake-device-config-token-for-tests";
pub const MARKET_AUTH: &str = "fake-androidmarket-auth-for-tests";
pub const ANDROID_ID: &str = "feedfacecafebeef";
pub const CONSISTENCY: &str = "fake-consistency-token-for-tests";
pub const EMAIL: &str = "player@example.test";

// Wire bytes built field by field with upstream's numbers, independent of the prost structs.
pub fn field(tag: u32, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_key(tag, WireType::LengthDelimited, &mut out);
    encode_varint(value.len() as u64, &mut out);
    out.extend_from_slice(value);
    out
}

fn flag(tag: u32) -> Vec<u8> {
    let mut out = Vec::new();
    encode_key(tag, WireType::Varint, &mut out);
    encode_varint(1, &mut out);
    out
}

pub fn wrapper_with(payload_tag: u32, message: &[u8]) -> Vec<u8> {
    field(1, &field(payload_tag, message))
}

pub fn toc(parts: &[Vec<u8>]) -> Vec<u8> {
    wrapper_with(6, &parts.concat())
}

pub fn toc_with_terms(cookie: &str) -> Vec<u8> {
    toc(&[
        field(3, TERMS.as_bytes()),
        field(6, MARKETING.as_bytes()),
        field(7, TOS_TOKEN.as_bytes()),
        field(22, cookie.as_bytes()),
    ])
}

fn toc_asking_for_upload() -> Vec<u8> {
    toc(&[flag(11), field(22, COOKIE_1.as_bytes())])
}

fn toc_response(bytes: &[u8]) -> TocResponse {
    ResponseWrapper::decode(bytes)
        .unwrap()
        .payload
        .unwrap()
        .toc_response
        .unwrap()
}

pub fn assert_hides_secrets(text: &str) {
    for secret in [
        TOS_TOKEN,
        COOKIE_1,
        COOKIE_2,
        CONFIG_TOKEN,
        MARKET_AUTH,
        ANDROID_ID,
        CONSISTENCY,
        EMAIL,
        "127.0.0.1",
    ] {
        assert!(!text.contains(secret), "{secret:?} leaked: {text}");
    }
}

#[test]
fn a_toc_with_a_token_and_terms_asks_for_them() {
    let toc = Toc::from(toc_response(&toc_with_terms(COOKIE_1)));
    assert_eq!(
        toc.terms,
        TermsState::Required {
            content: TERMS.into(),
            marketing_checkbox_text: Some(MARKETING.into()),
        }
    );
    assert_eq!(toc.tos_token.as_ref().map(Secret::expose), Some(TOS_TOKEN));
    assert!(!toc.requires_upload_device_config);
    assert_hides_secrets(&format!("{toc:?}"));
}

#[test]
fn a_toc_without_both_token_and_terms_asks_for_nothing() {
    for parts in [
        vec![field(22, COOKIE_1.as_bytes())],
        vec![field(3, TERMS.as_bytes())],
        vec![field(7, TOS_TOKEN.as_bytes())],
    ] {
        let toc = Toc::from(toc_response(&toc(&parts)));
        assert_eq!(toc.terms, TermsState::NotRequired);
    }
    let asking = Toc::from(toc_response(&toc_asking_for_upload()));
    assert!(asking.requires_upload_device_config);
    assert_eq!(asking.cookie.as_ref().map(Secret::expose), Some(COOKIE_1));
}

#[test]
fn the_terms_state_prints_as_the_cli_line_and_never_shows_the_token() {
    assert_eq!(
        TermsState::NotRequired.to_string(),
        "terms: accepted or not required"
    );
    let toc = Toc::from(toc_response(&toc_with_terms(COOKIE_1)));
    assert_eq!(
        toc.terms.to_string(),
        format!("terms: Google asks you to accept the Google Play terms\n{TERMS}")
    );
}

#[test]
fn the_upload_carries_the_profile_and_a_short_description_without_ids() {
    let request = upload_request();
    let bytes = request.encode_to_vec();
    let mut buf = bytes.as_slice();
    let mut fields = BTreeSet::new();
    while !buf.is_empty() {
        let (tag, wire_type) = prost::encoding::decode_key(&mut buf).unwrap();
        fields.insert(tag);
        prost::encoding::skip_field(wire_type, tag, &mut buf, Default::default()).unwrap();
    }
    assert_eq!(fields, BTreeSet::from([1, 4, 6]));
    let short = request.short_description.unwrap();
    assert_eq!(short.brand.as_deref(), Some("diy"));
    assert_eq!(short.manufacturer.as_deref(), Some("diy"));
    assert_eq!(
        short.fingerprint.as_deref(),
        Some("diy/desktop/desktop:6.0/DSKTOP/desktop:user/release-keys")
    );
    assert_eq!(short.user_count, Some(1));
    assert_eq!(short.security_patch.as_deref(), Some(""));
    let config = request.device_configuration.unwrap();
    assert_eq!(config.native_platform, ["arm64-v8a"]);
}

#[test]
fn an_error_answer_gives_googles_message_or_the_status() {
    let refused = field(2, &field(2, b"Fake refusal for tests"));
    let answer = |status, body: &[u8]| Answer {
        status,
        body: body.to_vec(),
    };
    assert_eq!(
        parse(answer(403, &refused)).unwrap_err(),
        PlayError::Refused("Fake refusal for tests".into())
    );
    assert_eq!(
        parse(answer(403, b"")).unwrap_err(),
        PlayError::Http(HttpError::Status(403))
    );
    assert_eq!(
        parse(answer(200, b"\xff\xff\xff")).unwrap_err(),
        PlayError::Unreadable
    );
}

#[test]
fn the_terms_print_without_terminal_controls_and_stay_raw_in_the_state() {
    let content = "<p>a\x1b]52;c;ZXZpbA==\x07b\u{202e}c\r\nd\u{9b}31m</p>";
    let terms = TermsState::Required {
        content: content.into(),
        marketing_checkbox_text: None,
    };
    assert_eq!(
        terms.to_string(),
        "terms: Google asks you to accept the Google Play terms\n<p>a]52;c;ZXZpbA==bc\nd31m</p>"
    );
    let TermsState::Required { content: kept, .. } = &terms else {
        unreachable!()
    };
    assert_eq!(kept, content);
    let lines = TermsState::Required {
        content: "a\rb\tc\u{7f}\u{9d}d\n".into(),
        marketing_checkbox_text: None,
    };
    assert!(lines.to_string().ends_with("\na\nb cd\n"), "{lines}");
}

#[test]
fn invisible_and_direction_characters_are_dropped_from_everything_shown() {
    let hidden = [
        '\u{061c}',
        '\u{200b}',
        '\u{200f}',
        '\u{202a}',
        '\u{2060}',
        '\u{2062}',
        '\u{2064}',
        '\u{2066}',
        '\u{2069}',
        '\u{feff}',
        '\u{e0000}',
        '\u{e0041}',
        '\u{e007f}',
        '\u{00ad}',
        '\u{034f}',
        '\u{180e}',
        '\u{3164}',
        '\u{206a}',
        '\u{206f}',
        '\u{fff9}',
        '\u{fffb}',
        '\u{fe00}',
        '\u{fe0f}',
        '\u{e0100}',
        '\u{e01ef}',
    ];
    let text: String = hidden.iter().flat_map(|&c| ['x', c]).collect();
    let terms = TermsState::Required {
        content: text.clone(),
        marketing_checkbox_text: None,
    };
    let expected = "x".repeat(hidden.len());
    assert!(
        terms.to_string().ends_with(&format!("\n{expected}")),
        "{terms:?}"
    );
    let refused = parse(Answer {
        status: 403,
        body: field(2, &field(2, text.as_bytes())),
    });
    assert_eq!(refused.unwrap_err(), PlayError::Refused(expected));
}

#[test]
fn googles_message_is_shown_without_control_characters_and_capped() {
    let refusal = |message: &str| {
        parse(Answer {
            status: 403,
            body: field(2, &field(2, message.as_bytes())),
        })
        .unwrap_err()
    };
    assert_eq!(
        refusal("\x1b[31mNot\tavailable\r\n  in \u{202e}your\x07 country\x1b[0m"),
        PlayError::Refused("[31mNot available in your country[0m".into())
    );
    let long = refusal(&"x".repeat(500));
    let PlayError::Refused(text) = &long else {
        panic!("{long:?}");
    };
    assert_eq!(text.chars().count(), 201);
    assert!(text.ends_with("x…"), "{text}");
    assert_eq!(
        refusal("\x1b\x07 \n"),
        PlayError::Http(HttpError::Status(403))
    );
}

#[test]
fn unicode_line_and_paragraph_separators_print_as_line_breaks() {
    let terms = TermsState::Required {
        content: "a\u{85}b\u{2028}c\u{2029}d".into(),
        marketing_checkbox_text: None,
    };
    assert!(terms.to_string().ends_with("\na\nb\nc\nd"), "{terms:?}");
}

/// Compiles only while `$t` lacks each listed trait: with the trait present, `some_item` is ambiguous.
macro_rules! assert_not_impl {
    ($t:ty: $($bound:path),+) => {$({
        trait AmbiguousIfImpl<A> {
            fn some_item() {}
        }
        impl<T: ?Sized> AmbiguousIfImpl<()> for T {}
        struct Implemented;
        impl<T: ?Sized + $bound> AmbiguousIfImpl<Implemented> for T {}
        let _ = <$t as AmbiguousIfImpl<_>>::some_item;
    })+};
}

#[test]
fn consent_cannot_be_defaulted_copied_or_read_from_data() {
    assert_not_impl!(TermsConsent: Default, Clone, Copy, serde::de::DeserializeOwned);
}

#[test]
fn the_terms_hash_is_the_lowercase_sha256_of_the_raw_content() {
    assert_eq!(terms_hash(TERMS), TERMS_SHA256);
    assert_ne!(terms_hash(&format!("{TERMS} ")), TERMS_SHA256);
}

/// The `.rs` files under `dir`, leaving out test files: `tests.rs` and `tests/` folders.
fn sources(dir: &std::path::Path, found: &mut Vec<(std::path::PathBuf, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() && name != "tests" {
            sources(&path, found);
        } else if name.ends_with(".rs") && name != "tests.rs" {
            let text = std::fs::read_to_string(&path).unwrap();
            found.push((path, text));
        }
    }
}

/// Only a successful `acceptTos` sent from `accept_shown_terms` may record an acceptance (ADR-002).
#[test]
fn only_accept_shown_terms_writes_the_accepted_terms() {
    let core = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for dir in ["src", "../launcher-cli/src", "../../src-tauri/src"] {
        sources(&core.join(dir), &mut found);
    }
    assert!(found.len() > 20, "only {} files read", found.len());
    let mut users: Vec<_> = found
        .iter()
        .filter(|(_, text)| text.contains("Key::AcceptedTerms"))
        .map(|(path, _)| {
            path.strip_prefix(core)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    users.sort();
    assert_eq!(
        users,
        [
            "src/google/checkin/mod.rs",
            "src/google/play/mod.rs",
            "src/keychain/mod.rs"
        ]
    );
    let writes: Vec<_> = found
        .iter()
        .flat_map(|(path, text)| {
            text.match_indices("set(Key::AcceptedTerms")
                .map(move |(at, _)| (path, at))
        })
        .collect();
    assert_eq!(writes.len(), 1, "{writes:?}");
    let source = include_str!("mod.rs");
    let start = source.find("pub fn accept_shown_terms(").unwrap();
    let end = start + source[start..].find("\n}\n").unwrap();
    let body = &source[start..end];
    let sent = body.find("accept_terms(terms, consent())").unwrap();
    let checked = body.find("if acceptance == Acceptance::Accepted").unwrap();
    let written = body.find("set(Key::AcceptedTerms").unwrap();
    assert!(sent < checked && checked < written, "{body}");
}

// The tests below talk to a plain-http mock, which only debug builds allow.
#[cfg(debug_assertions)]
pub mod mock {
    use mockito::{Matcher, Mock, Server, ServerGuard};

    use super::*;
    use crate::google::device::finsky_user_agent;
    use crate::keychain::MemoryStore;

    pub const CHANGED_TERMS: &str = "<p>Changed fake Play terms for tests</p>";

    fn upload_answer() -> Vec<u8> {
        wrapper_with(28, &field(1, CONFIG_TOKEN.as_bytes()))
    }

    pub struct Google {
        pub server: ServerGuard,
        pub accept: Mock,
        pub service_tokens: Mock,
    }

    impl Google {
        pub fn new() -> Self {
            Self::expecting_service_tokens(1)
        }

        /// `accept` counts every `acceptTos` request, whatever it carries; none is expected.
        pub fn expecting_service_tokens(count: usize) -> Self {
            let mut server = Server::new();
            let service_tokens = server
                .mock("POST", "/auth")
                .match_body(Matcher::Regex("&service=androidmarket&".into()))
                .with_body(format!("Auth={MARKET_AUTH}\nExpires=3600\n"))
                .expect(count)
                .create();
            let accept = server
                .mock("POST", Matcher::Regex("acceptTos".into()))
                .expect(0)
                .create();
            Self {
                server,
                accept,
                service_tokens,
            }
        }

        /// A Play request carrying every header ADR-006 lists, and the toc cookie and device config token only
        /// as given.
        pub fn play(
            &mut self,
            method: &str,
            path: &str,
            cookie: Option<&str>,
            config_token: Option<&str>,
        ) -> mockito::Mock {
            let value = |v: Option<&str>| v.map_or(Matcher::Missing, |v| Matcher::Exact(v.into()));
            self.server
                .mock(method, format!("/fdfe/{path}").as_str())
                .match_header("user-agent", finsky_user_agent().as_str())
                .match_header(
                    "authorization",
                    format!("GoogleLogin auth={MARKET_AUTH}").as_str(),
                )
                .match_header("accept-language", "en-US")
                .match_header("x-dfe-device-id", ANDROID_ID)
                .match_header("x-dfe-network-type", "4")
                .match_header("x-dfe-request-params", "timeoutMs=2500")
                .match_header("x-dfe-client-id", "am-android-google")
                .match_header("x-dfe-device-checkin-consistency-token", CONSISTENCY)
                .match_header("x-dfe-encoded-targets", "CAE=")
                .match_header("x-dfe-content-filters", Matcher::Missing)
                .match_header("x-dfe-cookie", value(cookie))
                .match_header("x-dfe-device-config-token", value(config_token))
        }

        pub fn endpoint(&self) -> crate::endpoints::Google {
            crate::endpoints::Google {
                base: self.server.url(),
            }
        }

        fn setup(&self, store: &MemoryStore) -> Result<TermsState, PlayError> {
            setup(&Http::new(), &self.endpoint(), store)
        }

        /// userSettings, then one toc answering `toc_body`.
        pub fn serve_setup(&mut self, toc_body: Vec<u8>) -> [Mock; 2] {
            [
                self.play("GET", "userSettings", None, None).create(),
                self.play("GET", "toc", None, None)
                    .with_body(toc_body)
                    .create(),
            ]
        }

        /// The one acceptTos request bmac may send: marketing e-mails off and the token of the toc just read.
        pub fn accept_once(&mut self) -> mockito::Mock {
            self.play("POST", "acceptTos", Some(COOKIE_1), None)
                .match_header("content-type", "application/x-www-form-urlencoded")
                .match_body(Matcher::Exact(format!("toscme=false&tost={TOS_TOKEN}")))
                .expect(1)
        }

        /// Reads the terms and, when given a consent, accepts them, in one process as `bmac google terms
        /// --accept` does.
        fn accept(
            &self,
            store: &MemoryStore,
            consent: TermsConsent,
        ) -> (TermsState, Result<Acceptance, AcceptError>) {
            let http = Http::new();
            let terms = terms(&http, &self.endpoint(), store).unwrap();
            let state = terms.state().clone();
            (state, accept_terms(terms, consent))
        }

        /// Accepts the terms only if they are `shown`, as both the app and `bmac google terms --accept` do.
        pub fn accept_shown(
            &self,
            store: &MemoryStore,
            shown: &str,
            consent: impl FnOnce() -> TermsConsent,
        ) -> Result<Acceptance, AcceptError> {
            accept_shown_terms(&Http::new(), &self.endpoint(), store, shown, consent)
        }
    }

    pub fn checked_in() -> MemoryStore {
        let store = MemoryStore::default();
        for (key, value) in [
            (Key::AccountToken, "fake-account-token-for-tests"),
            (Key::Email, EMAIL),
            (Key::AndroidId, ANDROID_ID),
            (Key::CheckinConsistencyToken, CONSISTENCY),
        ] {
            store.set(key, &Secret::new(value)).unwrap();
        }
        store
    }

    fn stored(store: &MemoryStore, key: Key) -> Option<String> {
        store
            .get(key)
            .unwrap()
            .map(|value| value.expose().to_owned())
    }

    #[test]
    fn a_toc_asking_for_upload_runs_one_upload_and_a_second_toc_and_stores_both_tokens() {
        let mut google = Google::new();
        let settings = google.play("GET", "userSettings", None, None).create();
        let first = google
            .play("GET", "toc", None, None)
            .with_body(toc_asking_for_upload())
            .create();
        let upload = google
            .play("POST", "uploadDeviceConfig", Some(COOKIE_1), None)
            .match_header("content-type", "application/x-protobuf")
            .match_request(|request| {
                request
                    .body()
                    .ok()
                    .and_then(|body| UploadDeviceConfigRequest::decode(body.as_slice()).ok())
                    .is_some_and(|sent| sent == upload_request())
            })
            .with_body(upload_answer())
            .create();
        let second = google
            .play("GET", "toc", Some(COOKIE_1), Some(CONFIG_TOKEN))
            .with_body(toc_with_terms(COOKIE_2))
            .create();
        let store = checked_in();

        let terms = google.setup(&store).unwrap();

        for mock in [&settings, &first, &upload, &second, &google.accept] {
            mock.assert();
        }
        assert_eq!(
            terms,
            TermsState::Required {
                content: TERMS.into(),
                marketing_checkbox_text: Some(MARKETING.into()),
            }
        );
        assert_eq!(
            stored(&store, Key::DeviceConfigToken).as_deref(),
            Some(CONFIG_TOKEN)
        );
        assert_eq!(stored(&store, Key::TocCookie).as_deref(), Some(COOKIE_2));
        assert_hides_secrets(&format!("{terms:?}"));
    }

    #[test]
    fn a_toc_asking_for_nothing_sends_one_toc_with_the_stored_tokens_and_no_upload() {
        let mut google = Google::new();
        let store = checked_in();
        store.set(Key::TocCookie, &Secret::new(COOKIE_1)).unwrap();
        store
            .set(Key::DeviceConfigToken, &Secret::new(CONFIG_TOKEN))
            .unwrap();
        let settings = google
            .play("GET", "userSettings", Some(COOKIE_1), None)
            .create();
        let toc = google
            .play("GET", "toc", Some(COOKIE_1), Some(CONFIG_TOKEN))
            .with_body(super::toc(&[field(22, COOKIE_2.as_bytes())]))
            .expect(1)
            .create();
        let upload = google
            .server
            .mock("POST", "/fdfe/uploadDeviceConfig")
            .expect(0)
            .create();

        assert_eq!(google.setup(&store), Ok(TermsState::NotRequired));

        for mock in [&settings, &toc, &upload, &google.accept] {
            mock.assert();
        }
        assert_eq!(stored(&store, Key::TocCookie).as_deref(), Some(COOKIE_2));
    }

    #[test]
    fn signing_in_as_another_account_drops_the_play_tokens() {
        let mut google = Google::new();
        google
            .server
            .mock("POST", "/auth")
            .match_body(Matcher::Regex("&ACCESS_TOKEN=1&".into()))
            .with_body("Token=fake-account-token-b-for-tests\nEmail=other@example.test\n")
            .create();
        let play_tokens = [Key::TocCookie, Key::DeviceConfigToken, Key::AcceptedTerms];
        let store = checked_in();
        for key in play_tokens {
            store.set(key, &Secret::new(COOKIE_1)).unwrap();
        }
        let http = Http::new();
        let endpoint = crate::endpoints::Google {
            base: google.server.url(),
        };
        let client = crate::google::auth::Client::new(&http, &endpoint);
        crate::google::sign_in(&client, &store, &Secret::new("fake-oauth-for-tests")).unwrap();
        for key in play_tokens {
            assert_eq!(store.get(key), Ok(None), "{}", key.name());
        }
    }

    #[test]
    fn a_401_refreshes_the_service_token_once_then_fails_without_leaking() {
        let mut google = Google::expecting_service_tokens(2);
        let settings = google
            .play("GET", "userSettings", None, None)
            .with_status(401)
            .with_body(MARKET_AUTH)
            .expect(2)
            .create();
        let store = checked_in();

        let error = google.setup(&store).unwrap_err();

        settings.assert();
        google.service_tokens.assert();
        google.accept.assert();
        assert_eq!(error, PlayError::Http(HttpError::Status(401)));
        let text = format!("{error} {error:?}");
        assert!(text.contains("Google Play"), "{text}");
        assert_hides_secrets(&text);
        assert!(!text.contains(&google.server.url()), "{text}");
    }

    #[test]
    fn without_a_check_in_nothing_is_sent() {
        let mut google = Google::new();
        let any = google.server.mock("GET", Matcher::Any).expect(0).create();
        let store = checked_in();
        store.delete(Key::AndroidId).unwrap();
        assert_eq!(google.setup(&store), Err(PlayError::NotCheckedIn));
        assert_eq!(
            google.setup(&MemoryStore::default()),
            Err(PlayError::NotSignedIn)
        );
        any.assert();
        google.accept.assert();
    }

    fn required() -> TermsState {
        TermsState::Required {
            content: TERMS.into(),
            marketing_checkbox_text: Some(MARKETING.into()),
        }
    }

    #[test]
    fn accepting_sends_the_fresh_toc_token_with_marketing_emails_off() {
        let mut google = Google::new();
        let setup = google.serve_setup(toc_with_terms(COOKIE_1));
        let accept = google
            .accept_once()
            .with_body(wrapper_with(22, &[]))
            .create();
        let store = checked_in();

        let accepted = google.accept(&store, TermsConsent::from_user_action());

        assert_eq!(accepted, (required(), Ok(Acceptance::Accepted)));
        for mock in setup.iter().chain([&accept, &google.accept]) {
            mock.assert();
        }
    }

    #[test]
    fn accepting_when_google_asks_for_nothing_sends_nothing() {
        let mut google = Google::new();
        let setup = google.serve_setup(super::toc(&[field(22, COOKIE_1.as_bytes())]));
        let store = checked_in();

        let accepted = google.accept(&store, TermsConsent::from_user_action());

        assert_eq!(
            accepted,
            (TermsState::NotRequired, Ok(Acceptance::NothingToAccept))
        );
        for mock in setup.iter().chain([&google.accept]) {
            mock.assert();
        }
    }

    #[test]
    fn a_refused_accept_is_sent_once_and_never_retried() {
        let mut google = Google::new();
        google.serve_setup(toc_with_terms(COOKIE_1));
        let accept = google.accept_once().with_status(401).create();
        let store = checked_in();

        let (_, accepted) = google.accept(&store, TermsConsent::from_user_action());
        let error = accepted.unwrap_err();

        assert_eq!(error, AcceptError(PlayError::Http(HttpError::Status(401))));
        assert_eq!(
            error.to_string(),
            "accepting the Google Play terms failed: the server answered HTTP 401"
        );
        accept.assert();
        google.service_tokens.assert();
        google.accept.assert();
        assert_hides_secrets(&format!("{error} {error:?}"));
    }

    #[test]
    fn an_accept_answer_without_its_response_is_an_error() {
        let mut google = Google::new();
        google.serve_setup(toc_with_terms(COOKIE_1));
        let accept = google
            .accept_once()
            .with_body(wrapper_with(6, &[]))
            .create();
        let store = checked_in();

        let (_, accepted) = google.accept(&store, TermsConsent::from_user_action());

        assert_eq!(
            accepted,
            Err(AcceptError(PlayError::Missing("terms acceptance")))
        );
        accept.assert();
    }

    #[test]
    fn a_play_call_while_terms_are_required_fails_and_accepts_nothing() {
        let mut google = Google::new();
        let setup = google.serve_setup(toc_with_terms(COOKIE_1));
        let store = checked_in();

        let error = ready(&Http::new(), &google.endpoint(), &store).unwrap_err();

        assert_eq!(error, PlayError::TermsNotAccepted);
        assert_eq!(
            error.to_string(),
            "Google Play terms not accepted: run \"bmac google terms\" to read them"
        );
        for mock in setup.iter().chain([&google.accept]) {
            mock.assert();
        }
    }

    #[test]
    fn a_play_call_with_no_terms_asked_goes_ahead() {
        let mut google = Google::new();
        google.serve_setup(super::toc(&[field(22, COOKIE_1.as_bytes())]));
        let store = checked_in();
        assert_eq!(ready(&Http::new(), &google.endpoint(), &store), Ok(()));
        google.accept.assert();
    }

    fn no_consent() -> TermsConsent {
        panic!("a consent was made")
    }

    #[test]
    fn the_shown_terms_are_accepted_with_one_consent_and_one_accept_tos() {
        let mut google = Google::new();
        let setup = google.serve_setup(toc_with_terms(COOKIE_1));
        let accept = google
            .accept_once()
            .with_body(wrapper_with(22, &[]))
            .create();
        let store = checked_in();
        let mut consents = 0;

        let accepted = google.accept_shown(&store, TERMS, || {
            consents += 1;
            TermsConsent::from_user_action()
        });

        assert_eq!(accepted, Ok(Acceptance::Accepted));
        assert_eq!(consents, 1);
        for mock in setup.iter().chain([&accept, &google.accept]) {
            mock.assert();
        }
    }

    /// The printed form of the terms is not what was shown: the comparison is with the raw content.
    #[test]
    fn terms_other_than_the_shown_ones_are_terms_changed_and_nothing_is_sent() {
        let printed = TermsState::Required {
            content: TERMS.into(),
            marketing_checkbox_text: None,
        }
        .to_string();
        for shown in [
            "<p>Older fake terms</p>",
            &format!("{TERMS} "),
            "",
            &printed,
        ] {
            let mut google = Google::new();
            google.serve_setup(toc_with_terms(COOKIE_1));
            let store = checked_in();

            let error = google.accept_shown(&store, shown, no_consent).unwrap_err();

            assert_eq!(error, AcceptError(PlayError::TermsChanged), "{shown:?}");
            assert_eq!(
                error.to_string(),
                "accepting the Google Play terms failed: Google asks for other terms than the ones shown, so \
                 nothing was sent"
            );
            google.accept.assert();
        }
    }

    #[test]
    fn with_no_terms_asked_for_nothing_is_sent_and_no_consent_is_made() {
        let mut google = Google::new();
        let setup = google.serve_setup(super::toc(&[field(22, COOKIE_1.as_bytes())]));
        let store = checked_in();

        let accepted = google.accept_shown(&store, TERMS, no_consent);

        assert_eq!(accepted, Ok(Acceptance::NothingToAccept));
        for mock in setup.iter().chain([&google.accept]) {
            mock.assert();
        }
    }

    #[test]
    fn a_failed_setup_makes_no_consent_and_sends_nothing() {
        let google = Google::new();
        let store = checked_in();
        store.delete(Key::AndroidId).unwrap();

        let accepted = google.accept_shown(&store, TERMS, no_consent);

        assert_eq!(accepted, Err(AcceptError(PlayError::NotCheckedIn)));
        google.accept.assert();
    }

    #[test]
    fn accepted_terms_are_remembered_and_google_repeating_them_needs_no_second_accept() {
        let mut google = Google::expecting_service_tokens(4);
        google.play("GET", "userSettings", None, None).create();
        google
            .play("GET", "toc", None, None)
            .with_body(toc_with_terms(COOKIE_1))
            .expect(1)
            .create();
        google
            .play("GET", "userSettings", Some(COOKIE_1), None)
            .create();
        let repeated = google
            .play("GET", "toc", Some(COOKIE_1), None)
            .with_body(toc_with_terms(COOKIE_1))
            .expect(3)
            .create();
        let accept = google
            .accept_once()
            .with_body(wrapper_with(22, &[]))
            .create();
        let store = checked_in();

        let accepted = google.accept_shown(&store, TERMS, TermsConsent::from_user_action);

        assert_eq!(accepted, Ok(Acceptance::Accepted));
        assert_eq!(
            stored(&store, Key::AcceptedTerms).as_deref(),
            Some(TERMS_SHA256)
        );
        assert_eq!(google.setup(&store), Ok(TermsState::NotRequired));
        assert_eq!(ready(&Http::new(), &google.endpoint(), &store), Ok(()));
        assert_eq!(
            google.accept_shown(&store, TERMS, no_consent),
            Ok(Acceptance::NothingToAccept)
        );
        for mock in [&repeated, &accept, &google.service_tokens, &google.accept] {
            mock.assert();
        }
    }

    #[test]
    fn terms_other_than_the_accepted_ones_are_asked_for_again() {
        let mut google = Google::new();
        let changed = super::toc(&[
            field(3, CHANGED_TERMS.as_bytes()),
            field(7, TOS_TOKEN.as_bytes()),
            field(22, COOKIE_1.as_bytes()),
        ]);
        google.serve_setup(changed);
        let store = checked_in();
        store
            .set(Key::AcceptedTerms, &Secret::new(TERMS_SHA256))
            .unwrap();

        assert_eq!(
            google.setup(&store),
            Ok(TermsState::Required {
                content: CHANGED_TERMS.into(),
                marketing_checkbox_text: None,
            })
        );
        google.accept.assert();
    }

    #[test]
    fn a_stored_hash_of_other_terms_does_not_let_a_play_call_through() {
        let mut google = Google::new();
        google.serve_setup(toc_with_terms(COOKIE_1));
        let store = checked_in();
        store
            .set(
                Key::AcceptedTerms,
                &Secret::new(TERMS_SHA256.to_uppercase()),
            )
            .unwrap();

        let error = ready(&Http::new(), &google.endpoint(), &store);

        assert_eq!(error, Err(PlayError::TermsNotAccepted));
        google.accept.assert();
    }

    #[test]
    fn nothing_is_remembered_unless_google_confirms_the_acceptance() {
        let refused = |google: &mut Google| google.accept_once().with_status(401).create();
        let unconfirmed = |google: &mut Google| {
            google
                .accept_once()
                .with_body(wrapper_with(6, &[]))
                .create()
        };
        for (answer, expected) in [
            (
                refused as fn(&mut Google) -> Mock,
                AcceptError(PlayError::Http(HttpError::Status(401))),
            ),
            (
                unconfirmed,
                AcceptError(PlayError::Missing("terms acceptance")),
            ),
        ] {
            let mut google = Google::new();
            google.serve_setup(toc_with_terms(COOKIE_1));
            let accept = answer(&mut google);
            let store = checked_in();

            let accepted = google.accept_shown(&store, TERMS, TermsConsent::from_user_action);

            assert_eq!(accepted, Err(expected));
            accept.assert();
            assert_eq!(stored(&store, Key::AcceptedTerms), None);
        }

        let mut google = Google::new();
        google.serve_setup(toc_with_terms(COOKIE_1));
        let store = checked_in();
        let changed = google.accept_shown(&store, CHANGED_TERMS, no_consent);
        assert_eq!(changed, Err(AcceptError(PlayError::TermsChanged)));
        assert_eq!(stored(&store, Key::AcceptedTerms), None);

        let mut google = Google::new();
        google.serve_setup(super::toc(&[field(22, COOKIE_1.as_bytes())]));
        let store = checked_in();
        let nothing = google.accept_shown(&store, TERMS, no_consent);
        assert_eq!(nothing, Ok(Acceptance::NothingToAccept));
        assert_eq!(stored(&store, Key::AcceptedTerms), None);
        google.accept.assert();
    }

    #[test]
    fn sign_out_forgets_the_accepted_terms() {
        let store = checked_in();
        store
            .set(Key::AcceptedTerms, &Secret::new(TERMS_SHA256))
            .unwrap();
        crate::keychain::sign_out(&store).unwrap();
        assert_eq!(stored(&store, Key::AcceptedTerms), None);
    }
}
