use std::collections::BTreeSet;
use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
use prost::Message;

use super::*;
use crate::google::proto::AndroidCheckinRequest;
use crate::keychain::MemoryStore;

const EMAIL: &str = "player@example.test";
const AC2DM: &str = "fake-ac2dm-auth-for-tests";
/// The fixture's ids, in hex as stored.
const ANDROID_ID: &str = "feedfacecafebeef";
const SECURITY_TOKEN: &str = "123456789abcdef";
const CONSISTENCY_TOKEN: &str = "fake-consistency-token-for-tests";

fn fixture() -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/google/checkin_response.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn at(millis: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(millis)
}

/// Field numbers at the top level of `request` once encoded, read back from the wire.
fn top_level_fields(request: &AndroidCheckinRequest) -> BTreeSet<u32> {
    let mut fields = BTreeSet::new();
    let bytes = request.encode_to_vec();
    let mut buf = bytes.as_slice();
    while !buf.is_empty() {
        let (tag, wire_type) = prost::encoding::decode_key(&mut buf).unwrap();
        fields.insert(tag);
        prost::encoding::skip_field(wire_type, tag, &mut buf, Default::default()).unwrap();
    }
    fields
}

fn assert_hides_secrets(text: &str) {
    for secret in [
        EMAIL,
        AC2DM,
        ANDROID_ID,
        SECURITY_TOKEN,
        CONSISTENCY_TOKEN,
        "fake-account-token",
        "127.0.0.1",
    ] {
        assert!(!text.contains(secret), "{secret:?} leaked: {text}");
    }
}

#[test]
fn first_request_has_the_profile_cookies_and_event_and_no_ids() {
    let request = request(EMAIL, &Secret::new(AC2DM), None, at(1_000_000));
    // The profile's fields plus `accountCookie` [11]; no `id` [2], `securityToken` [13] or consistency token [25].
    assert_eq!(
        top_level_fields(&request),
        BTreeSet::from([4, 6, 7, 11, 12, 14, 18, 20, 22])
    );
    assert_eq!(request.account_cookie, [format!("[{EMAIL}]"), AC2DM.into()]);
    assert_eq!((request.version, request.fragment), (Some(3), Some(0)));
    let checkin = request.checkin.unwrap();
    assert_eq!(checkin.last_checkin_msec, Some(0));
    assert_eq!(checkin.event.len(), 1);
    assert_eq!(checkin.event[0].tag.as_deref(), Some("event_log_start"));
    assert_eq!(checkin.event[0].time_msec, Some(1_000_000 - 120_000));
    assert_eq!(checkin.build.unwrap().model.as_deref(), Some("DIY_D001"));
}

#[test]
fn later_request_sends_the_stored_ids_and_no_event() {
    let previous = Previous {
        android_id: 0xfeed_face_cafe_beef,
        security_token: 0x0123_4567_89ab_cdef,
        consistency_token: Secret::new(CONSISTENCY_TOKEN),
        time_ms: 1_700_000_000_000,
    };
    let request = request(EMAIL, &Secret::new(AC2DM), Some(&previous), at(0));
    assert_eq!(
        top_level_fields(&request),
        BTreeSet::from([2, 4, 6, 7, 11, 12, 13, 14, 18, 20, 22, 25])
    );
    assert_eq!(request.id.map(|id| id as u64), Some(0xfeed_face_cafe_beef));
    assert_eq!(request.security_token, Some(0x0123_4567_89ab_cdef));
    assert_eq!(
        request.device_data_version_info.as_deref(),
        Some(CONSISTENCY_TOKEN)
    );
    let checkin = request.checkin.unwrap();
    assert_eq!(checkin.last_checkin_msec, Some(1_700_000_000_000));
    assert!(checkin.event.is_empty());
}

#[test]
fn gzip_round_trips() {
    let body = gzip(b"check-in body");
    assert_eq!(&body[..2], [0x1f, 0x8b]);
    let mut plain = Vec::new();
    GzDecoder::new(body.as_slice())
        .read_to_end(&mut plain)
        .unwrap();
    assert_eq!(plain, b"check-in body");
}

#[test]
fn fixture_answer_is_saved_and_read_back_as_the_previous_check_in() {
    let store = MemoryStore::default();
    save(&store, parse(&fixture()).unwrap()).unwrap();
    let stored = |key| store.get(key).unwrap().unwrap().expose().to_owned();
    assert_eq!(stored(Key::AndroidId), ANDROID_ID);
    assert_eq!(stored(Key::SecurityToken), SECURITY_TOKEN);
    assert_eq!(stored(Key::CheckinConsistencyToken), CONSISTENCY_TOKEN);
    assert_eq!(stored(Key::CheckinTimeMs), "1700000000000");
    assert_eq!(stored(Key::Profile), PROFILE_VERSION.to_string());

    let previous = Previous::load(&store).unwrap().unwrap();
    assert_eq!(previous.android_id, 0xfeed_face_cafe_beef);
    assert_eq!(previous.security_token, 0x0123_4567_89ab_cdef);
    assert_eq!(previous.time_ms, 1_700_000_000_000);
}

#[test]
fn a_check_in_made_with_another_profile_is_not_continued() {
    let store = MemoryStore::default();
    save(&store, parse(&fixture()).unwrap()).unwrap();
    store
        .set(
            Key::Profile,
            &Secret::new(format!("{}", PROFILE_VERSION + 1)),
        )
        .unwrap();
    assert!(Previous::load(&store).unwrap().is_none());
    store.delete(Key::Profile).unwrap();
    assert!(Previous::load(&store).unwrap().is_none());
}

/// A memory store whose writes of one key fail.
struct FailingWrite {
    inner: MemoryStore,
    failing: Key,
}

impl TokenStore for FailingWrite {
    fn get(&self, key: Key) -> Result<Option<Secret>, keychain::Error> {
        self.inner.get(key)
    }
    fn set(&self, key: Key, value: &Secret) -> Result<(), keychain::Error> {
        if key == self.failing {
            return Err(keychain::Error::Keychain {
                code: -25293,
                message: "denied".into(),
            });
        }
        self.inner.set(key, value)
    }
    fn delete(&self, key: Key) -> Result<bool, keychain::Error> {
        self.inner.delete(key)
    }
}

#[test]
fn a_check_in_stored_in_part_is_not_continued() {
    let store = FailingWrite {
        inner: MemoryStore::default(),
        failing: Key::SecurityToken,
    };
    save(&store.inner, parse(&fixture()).unwrap()).unwrap();
    assert!(Previous::load(&store).unwrap().is_some());
    assert!(save(&store, parse(&fixture()).unwrap()).is_err());
    assert!(Previous::load(&store).unwrap().is_none());
}

#[test]
fn a_stored_check_in_time_of_zero_or_none_means_a_first_check_in() {
    let store = MemoryStore::default();
    save(&store, parse(&fixture()).unwrap()).unwrap();
    store.set(Key::CheckinTimeMs, &Secret::new("0")).unwrap();
    assert!(Previous::load(&store).unwrap().is_none());
    store.delete(Key::CheckinTimeMs).unwrap();
    assert!(Previous::load(&store).unwrap().is_none());
}

#[test]
fn a_later_check_in_sends_the_consistency_token_even_when_empty() {
    let store = MemoryStore::default();
    save(&store, parse(&fixture()).unwrap()).unwrap();
    store.delete(Key::CheckinConsistencyToken).unwrap();
    let previous = Previous::load(&store).unwrap().unwrap();
    let request = request(EMAIL, &Secret::new(AC2DM), Some(&previous), at(0));
    assert!(top_level_fields(&request).contains(&25));
    assert_eq!(request.device_data_version_info.as_deref(), Some(""));
}

#[test]
fn unreadable_or_idless_answers_are_errors() {
    assert_eq!(
        parse(b"\xff\xff\xff").unwrap_err(),
        CheckinError::Unreadable
    );
    assert_eq!(parse(&[]).unwrap_err(), CheckinError::Missing("android id"));
    // `timeMsec` only: a well-formed answer that still assigns no ids.
    assert_eq!(
        parse(&[0x18, 0x01]).unwrap_err(),
        CheckinError::Missing("android id")
    );
}

#[test]
fn errors_name_the_step() {
    for error in [
        CheckinError::Unreadable,
        CheckinError::Missing("android id"),
        CheckinError::Http(HttpError::Status(500)),
    ] {
        let text = error.to_string();
        assert!(text.starts_with("device check-in failed: "), "{text}");
    }
    assert_eq!(CheckinError::NotSignedIn.to_string(), "not signed in");
}

#[test]
fn debug_of_check_in_messages_shows_no_value() {
    let request = request(EMAIL, &Secret::new(AC2DM), None, at(0));
    let answer =
        crate::google::proto::AndroidCheckinResponse::decode(fixture().as_slice()).unwrap();
    assert_hides_secrets(&format!("{request:?} {answer:?}"));
}

// The tests below talk to a plain-http mock, which only debug builds allow.
#[cfg(debug_assertions)]
mod mock {
    use std::sync::{Arc, Mutex};

    use mockito::{Matcher, Mock, Server, ServerGuard};

    use super::*;
    use crate::google::auth::Client;

    /// A mock Google answering the `ac2dm` service token request and check-in, keeping each check-in body
    /// decompressed and decoded.
    struct Google {
        server: ServerGuard,
        bodies: Arc<Mutex<Vec<AndroidCheckinRequest>>>,
    }

    impl Google {
        fn new() -> Self {
            let mut server = Server::new();
            server
                .mock("POST", "/auth")
                .match_body(Matcher::AllOf(vec![
                    Matcher::Regex("&check_email=1&".into()),
                    Matcher::Regex("&service=ac2dm&".into()),
                ]))
                .with_body(format!("Auth={AC2DM}\nExpires=3600\n"))
                .create();
            Self {
                server,
                bodies: Arc::default(),
            }
        }

        fn checkin(&mut self, status: usize, body: Vec<u8>) -> Mock {
            let bodies = Arc::clone(&self.bodies);
            self.server
                .mock("POST", "/checkin")
                .match_header("content-type", "application/x-protobuffer")
                .match_header("content-encoding", "gzip")
                .match_header("accept-encoding", Matcher::Regex("gzip".into()))
                .match_header(
                    "user-agent",
                    "Dalvik/2.1.0 (Linux; U; Android 6.0.1; DIY_D001 Build/DSKTOP)",
                )
                // A panic here would happen on mockito's thread and abort the test process, so a body that is
                // not gzip protobuf only fails to match.
                .match_request(move |request| {
                    let decoded = request.body().ok().and_then(|body| {
                        let mut plain = Vec::new();
                        GzDecoder::new(body.as_slice())
                            .read_to_end(&mut plain)
                            .ok()?;
                        AndroidCheckinRequest::decode(plain.as_slice()).ok()
                    });
                    let matched = decoded.is_some();
                    if let Some(decoded) = decoded {
                        bodies
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .push(decoded);
                    }
                    matched
                })
                .with_status(status)
                .with_body(body)
                .create()
        }

        fn endpoint(&self) -> crate::endpoints::Google {
            crate::endpoints::Google {
                base: self.server.url(),
            }
        }

        fn check_in(&self, store: &MemoryStore) -> Result<(), CheckinError> {
            check_in(&Http::new(), &self.endpoint(), store)
        }

        fn sent(&self) -> Vec<AndroidCheckinRequest> {
            self.bodies.lock().unwrap().clone()
        }
    }

    /// Signs in to a new store as [`EMAIL`].
    fn signed_in(google: &mut Google) -> MemoryStore {
        let store = MemoryStore::default();
        sign_in_as(google, &store, "fake-oauth-token-for-tests", EMAIL);
        store
    }

    /// Signs in through [`crate::google::sign_in`] against `google`, so the e-mail is stored as it would be.
    fn sign_in_as(google: &mut Google, store: &MemoryStore, oauth_token: &str, email: &str) {
        let mock = google
            .server
            .mock("POST", "/auth")
            .match_body(Matcher::Regex(format!(
                "&Token={oauth_token}&ACCESS_TOKEN=1&"
            )))
            .with_body(format!(
                "Token=fake-account-token-for-tests\nEmail={email}\n"
            ))
            .create();
        let http = Http::new();
        let signed_in_as = crate::google::sign_in(
            &Client::new(&http, &google.endpoint()),
            store,
            &Secret::new(oauth_token),
        )
        .unwrap();
        mock.assert();
        assert_eq!(signed_in_as, email);
    }

    #[test]
    fn signing_in_as_another_account_drops_the_old_check_in() {
        let other = "other-player@example.test";
        let mut google = Google::new();
        let store = signed_in(&mut google);
        let mock = google.checkin(200, fixture()).expect(2);
        google.check_in(&store).unwrap();
        sign_in_as(&mut google, &store, "fake-oauth-token-b-for-tests", other);
        for key in Key::CHECKIN {
            assert_eq!(store.get(key), Ok(None), "{}", key.name());
        }
        google.check_in(&store).unwrap();
        mock.assert();

        let sent = google.sent();
        let second = &sent[1];
        assert_eq!(second.account_cookie[0], format!("[{other}]"));
        assert_eq!((second.id, second.security_token), (None, None));
        assert_eq!(second.device_data_version_info, None);
    }

    #[test]
    fn check_in_sends_gzip_protobuf_with_the_account_cookies_and_stores_the_answer() {
        let mut google = Google::new();
        let store = signed_in(&mut google);
        assert_eq!(store.get(Key::Email).unwrap().unwrap().expose(), EMAIL);
        let mock = google.checkin(200, fixture());
        google.check_in(&store).unwrap();
        mock.assert();

        let sent = google.sent();
        let request = &sent[0];
        assert_eq!(request.account_cookie, [format!("[{EMAIL}]"), AC2DM.into()]);
        assert_eq!((request.version, request.fragment), (Some(3), Some(0)));
        assert_eq!((request.id, request.security_token), (None, None));
        assert_eq!(request.logging_id, Some(0));
        let config = request.device_configuration.as_ref().unwrap();
        assert_eq!(config.native_platform, ["arm64-v8a"]);
        let checkin = request.checkin.as_ref().unwrap();
        assert_eq!(checkin.device_type, Some(3));
        assert_eq!(checkin.event[0].tag.as_deref(), Some("event_log_start"));

        let stored = |key| store.get(key).unwrap().unwrap().expose().to_owned();
        assert_eq!(stored(Key::AndroidId), ANDROID_ID);
        assert_eq!(stored(Key::SecurityToken), SECURITY_TOKEN);
        assert_eq!(stored(Key::CheckinConsistencyToken), CONSISTENCY_TOKEN);
        assert_eq!(stored(Key::CheckinTimeMs), "1700000000000");
    }

    #[test]
    fn second_check_in_sends_the_stored_android_id_and_security_token() {
        let mut google = Google::new();
        let store = signed_in(&mut google);
        let mock = google.checkin(200, fixture()).expect(2);
        google.check_in(&store).unwrap();
        google.check_in(&store).unwrap();
        mock.assert();

        let sent = google.sent();
        let second = &sent[1];
        assert_eq!(second.id.map(|id| id as u64), Some(0xfeed_face_cafe_beef));
        assert_eq!(second.security_token, Some(0x0123_4567_89ab_cdef));
        assert_eq!(
            second.device_data_version_info.as_deref(),
            Some(CONSISTENCY_TOKEN)
        );
        let checkin = second.checkin.as_ref().unwrap();
        assert_eq!(checkin.last_checkin_msec, Some(1_700_000_000_000));
        assert!(checkin.event.is_empty());
    }

    #[test]
    fn a_refused_or_unreadable_check_in_names_the_step_stores_nothing_and_leaks_nothing() {
        let cases: [(usize, Vec<u8>, CheckinError); 4] = [
            (
                400,
                format!("Error={AC2DM}").into_bytes(),
                CheckinError::Http(HttpError::Status(400)),
            ),
            (500, fixture(), CheckinError::Http(HttpError::Status(500))),
            (204, Vec::new(), CheckinError::Http(HttpError::Status(204))),
            (200, b"\xff\xff\xff".to_vec(), CheckinError::Unreadable),
        ];
        for (status, body, expected) in cases {
            let mut google = Google::new();
            let store = signed_in(&mut google);
            google.checkin(status, body);
            let error = google.check_in(&store).unwrap_err();
            assert_eq!(error, expected, "HTTP {status}");
            let text = format!("{error} {error:?}");
            assert!(text.contains("check-in"), "{text}");
            assert_hides_secrets(&text);
            assert!(!text.contains(&google.server.url()), "{text}");
            for key in [Key::AndroidId, Key::SecurityToken, Key::Profile] {
                assert_eq!(store.get(key), Ok(None), "HTTP {status}");
            }
        }
    }

    #[test]
    fn a_fresh_check_in_drops_the_play_tokens_and_a_continued_one_keeps_them() {
        let play_tokens = [Key::DeviceConfigToken, Key::TocCookie, Key::AcceptedTerms];
        let mut google = Google::new();
        let store = signed_in(&mut google);
        let mock = google.checkin(200, fixture()).expect(2);
        for key in play_tokens {
            store
                .set(key, &Secret::new("fake-play-token-for-tests"))
                .unwrap();
        }
        google.check_in(&store).unwrap();
        for key in play_tokens {
            assert_eq!(store.get(key), Ok(None), "{}", key.name());
            store
                .set(key, &Secret::new("fake-play-token-for-tests"))
                .unwrap();
        }
        google.check_in(&store).unwrap();
        mock.assert();
        for key in play_tokens {
            assert!(store.get(key).unwrap().is_some(), "{}", key.name());
        }
    }

    #[test]
    fn without_an_account_nothing_is_sent() {
        let mut google = Google::new();
        let mock = google.checkin(200, fixture()).expect(0);
        let store = MemoryStore::default();
        assert_eq!(google.check_in(&store), Err(CheckinError::NotSignedIn));
        store
            .set(
                Key::AccountToken,
                &Secret::new("fake-account-token-for-tests"),
            )
            .unwrap();
        assert_eq!(google.check_in(&store), Err(CheckinError::NoEmail));
        mock.assert();
    }

    #[test]
    fn sign_out_removes_every_check_in_item() {
        let mut google = Google::new();
        let store = signed_in(&mut google);
        google.checkin(200, fixture());
        google.check_in(&store).unwrap();
        let stored = Key::ALL
            .iter()
            .filter(|&&key| store.get(key).unwrap().is_some())
            .count();
        assert!(stored > 2, "only {stored} items stored");
        assert_eq!(keychain::sign_out(&store), Ok(stored));
        for key in Key::ALL {
            assert_eq!(store.get(key), Ok(None), "{}", key.name());
        }
    }
}
