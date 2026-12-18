use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use prost::Message;
use prost::encoding::{WireType, encode_key, encode_varint};

use super::*;
use crate::google::play::tests::{assert_hides_secrets, field, wrapper_with};
use crate::google::proto::play::ResponseWrapper;

const VERSION_CODE: u64 = 972107201;
const BASE_URL: &str = "https://play.example.test/fake-base-url-for-tests";
const SPLIT_URL_1: &str = "https://play.example.test/fake-split-1-url-for-tests";
const SPLIT_URL_2: &str = "https://play.example.test/fake-split-2-url-for-tests";
const COOKIE_NAME: &str = "FakeDownloadCookieName";
const COOKIE_VALUE: &str = "fake-download-cookie-value-for-tests";
const SECOND_COOKIE_NAME: &str = "FakeSecondCookieName";
const SECOND_COOKIE_VALUE: &str = "fake-second-cookie-value-for-tests";
/// Base64 of 18 bytes: neither a SHA-1 nor a SHA-256.
const ODD_SIGNATURE: &str = "fake-signature-for-tests";
const BASE_SHA256: [u8; 32] = [7; 32];
const BASE_SHA1: [u8; 20] = [1; 20];
const SPLIT_SHA1: [u8; 20] = [9; 20];
const SPLIT_SHA256: [u8; 32] = [5; 32];

fn int(tag: u32, value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    encode_key(tag, WireType::Varint, &mut out);
    encode_varint(value, &mut out);
    out
}

fn text(tag: u32, value: &str) -> Vec<u8> {
    field(tag, value.as_bytes())
}

/// `SplitDeliveryData` with upstream's numbers: id [1], downloadSize [2], signature [4], downloadUrl [5].
fn split(id: &str, size: u64, signature: &str, url: &str) -> Vec<u8> {
    [text(1, id), int(2, size), text(4, signature), text(5, url)].concat()
}

/// `AndroidAppDeliveryData`: downloadSize [1], signature [2], downloadUrl [3], downloadAuthCookie [5],
/// splitDeliveryData [15], sha256 [19]; split sha256 [9]. The hashes are base64 of a raw digest, as ADR-006
/// decision 8 reads them. Only the first of the two cookies is used, as upstream does.
fn offered_data() -> Vec<u8> {
    [
        int(1, 2_000_000),
        text(2, &STANDARD.encode(BASE_SHA1)),
        text(3, BASE_URL),
        field(5, &[text(1, COOKIE_NAME), text(2, COOKIE_VALUE)].concat()),
        field(
            5,
            &[text(1, SECOND_COOKIE_NAME), text(2, SECOND_COOKIE_VALUE)].concat(),
        ),
        field(
            15,
            &split(
                "config.arm64_v8a",
                1_000_000,
                &URL_SAFE_NO_PAD.encode(SPLIT_SHA1),
                SPLIT_URL_1,
            ),
        ),
        field(
            15,
            &[
                split("config.xxhdpi", 500_000, ODD_SIGNATURE, SPLIT_URL_2),
                text(9, &STANDARD.encode(SPLIT_SHA256)),
            ]
            .concat(),
        ),
        text(19, &STANDARD.encode(BASE_SHA256)),
    ]
    .concat()
}

/// A `ResponseWrapper` whose `payload.deliveryResponse` [21] holds status [1] and appDeliveryData [2].
fn delivery_body(status: Option<u64>, data: Option<&[u8]>) -> Vec<u8> {
    let status = status.map(|status| int(1, status)).unwrap_or_default();
    let data = data.map(|data| field(2, data)).unwrap_or_default();
    wrapper_with(21, &[status, data].concat())
}

fn response(body: &[u8]) -> DeliveryResponse {
    ResponseWrapper::decode(body)
        .unwrap()
        .payload
        .and_then(|payload| payload.delivery_response)
        .unwrap_or_default()
}

fn assert_hides_delivery_secrets(text: &str) {
    assert_hides_secrets(text);
    for secret in [
        "example.test",
        COOKIE_NAME,
        COOKIE_VALUE,
        SECOND_COOKIE_NAME,
        SECOND_COOKIE_VALUE,
        ODD_SIGNATURE,
        &STANDARD.encode(BASE_SHA1),
        &STANDARD.encode(BASE_SHA256),
        &URL_SAFE_NO_PAD.encode(SPLIT_SHA1),
        &STANDARD.encode(SPLIT_SHA256),
    ] {
        assert!(!text.contains(secret), "{secret:?} leaked: {text}");
    }
}

fn assert_offered_plan(plan: &Plan) {
    assert_eq!(plan.version_code(), VERSION_CODE);
    let files: Vec<_> = plan
        .files()
        .map(|file| {
            (
                file.name(),
                file.split_id(),
                file.size(),
                file.url().expose(),
            )
        })
        .collect();
    assert_eq!(
        files,
        [
            ("base.apk", None, 2_000_000, BASE_URL),
            (
                "split_config.arm64_v8a.apk",
                Some("config.arm64_v8a"),
                1_000_000,
                SPLIT_URL_1
            ),
            (
                "split_config.xxhdpi.apk",
                Some("config.xxhdpi"),
                500_000,
                SPLIT_URL_2
            ),
        ]
    );
    let digests: Vec<_> = plan.files().map(PlanFile::digest).collect();
    assert_eq!(digests[0], Ok(&Digest::Sha256(BASE_SHA256)));
    assert_eq!(digests[1], Ok(&Digest::Sha1(SPLIT_SHA1)));
    assert_eq!(digests[2], Ok(&Digest::Sha256(SPLIT_SHA256)));
    assert_eq!(
        plan.cookie().map(Secret::expose),
        Some(format!("{COOKIE_NAME}={COOKIE_VALUE}").as_str())
    );
    assert_eq!(plan.total_size(), 3_500_000);
    assert_eq!(plan.to_string(), "licensed: yes, 1 base + 2 splits, 3.5 MB");
}

#[test]
fn the_plan_debug_shows_file_names_sizes_and_split_ids_only() {
    let plan = build(
        response(&delivery_body(Some(1), Some(&offered_data()))),
        VERSION_CODE,
        vec!["http://127.0.0.1:1".into()],
    )
    .unwrap();
    assert_offered_plan(&plan);
    let debug = format!("{plan:?}");
    for shown in [
        "base.apk",
        "split_config.arm64_v8a.apk",
        "\"config.xxhdpi\"",
        "2000000",
        "500000",
    ] {
        assert!(debug.contains(shown), "{shown:?} missing: {debug}");
    }
    assert_hides_delivery_secrets(&debug);
    for field in ["url", "cookie", "digest", "Sha", "origins", "Secret"] {
        assert!(!debug.contains(field), "{field:?} shown: {debug}");
    }
    let raw = response(&delivery_body(Some(1), Some(&offered_data())));
    assert_hides_delivery_secrets(&format!("{raw:?}"));
}

#[test]
fn an_answer_without_a_base_url_is_not_offered() {
    let no_url = [int(1, 2_000_000), text(2, ODD_SIGNATURE)].concat();
    for (body, status) in [
        (delivery_body(Some(3), None), Some(3)),
        (delivery_body(None, Some(&no_url)), None),
        (wrapper_with(6, &[]), None),
    ] {
        let error = build(response(&body), VERSION_CODE, Vec::new()).unwrap_err();
        assert_eq!(error, DeliveryError::NotOffered { status });
    }
    assert_eq!(
        DeliveryError::NotOffered { status: Some(3) }.to_string(),
        "Google Play offers no download of this version to this account: the account does not own the game, \
         or this version is not offered to it (status 3)"
    );
}

/// An answer with a base of `size` bytes at [`BASE_URL`], then `extra` fields of `AndroidAppDeliveryData`.
fn base_with(size: i64, extra: &[Vec<u8>]) -> DeliveryResponse {
    let data = [text(3, BASE_URL), int(1, size as u64), extra.concat()].concat();
    response(&delivery_body(Some(1), Some(&data)))
}

#[test]
fn a_file_without_a_usable_hash_is_planned_for_a_size_check_only() {
    let answer = base_with(
        1,
        &[field(15, &split("config.x", 1, ODD_SIGNATURE, SPLIT_URL_1))],
    );
    let plan = build(answer, VERSION_CODE, Vec::new()).unwrap();
    assert!(plan.splits()[0].digest().is_err());
}

#[test]
fn unusable_files_are_refused_without_showing_them() {
    let base = |size: i64, splits: &[Vec<u8>]| {
        let splits: Vec<_> = splits.iter().map(|split| field(15, split)).collect();
        base_with(size, &splits)
    };
    let cookie = |name: &str, value: &str| field(5, &[text(1, name), text(2, value)].concat());
    let good = split("config.arm64_v8a", 1, ODD_SIGNATURE, SPLIT_URL_1);
    let huge = |id: &str| split(id, i64::MAX as u64, "", SPLIT_URL_1);
    for (answer, why) in [
        (
            base(
                1,
                &[
                    split("config.XXHDPI", 1, "", SPLIT_URL_1),
                    split("config.xxhdpi", 1, "", SPLIT_URL_2),
                ],
            ),
            "a split id is missing, repeated or not a plain name",
        ),
        (
            base(i64::MAX, &[huge("config.a"), huge("config.b")]),
            "the files' total size is too large",
        ),
        (
            base_with(1, &[cookie("Fake\r\nX-Injected: 1", COOKIE_VALUE)]),
            "the download cookie has a control character",
        ),
        (
            base_with(1, &[cookie(COOKIE_NAME, "fake\nvalue\u{7f}")]),
            "the download cookie has a control character",
        ),
        (base(-1, &[]), "a file has no size"),
        (base(0, &[]), "a file has no size"),
        (
            base(1, &[split("../example.test", 1, "", SPLIT_URL_1)]),
            "a split id is missing, repeated or not a plain name",
        ),
        (
            base(1, &[good.clone(), good.clone()]),
            "a split id is missing, repeated or not a plain name",
        ),
        (
            base(1, &[[int(2, 1), text(5, SPLIT_URL_1)].concat()]),
            "a split id is missing, repeated or not a plain name",
        ),
        (
            base(1, &[split("config.x", 1, "", "")]),
            "a file has no download URL",
        ),
        (
            base(1, &[[text(1, "config.x"), text(5, SPLIT_URL_1)].concat()]),
            "a file has no size",
        ),
    ] {
        let error = build(answer, VERSION_CODE, Vec::new()).unwrap_err();
        assert_eq!(error, DeliveryError::BadPlan(why));
        assert_hides_delivery_secrets(&format!("{error} {error:?}"));
    }
}

// The tests below talk to a plain-http mock, which only debug builds allow.
#[cfg(debug_assertions)]
mod mock {
    use mockito::Matcher;

    use super::*;
    use crate::google::play::tests::mock::{CHANGED_TERMS, Google, checked_in};
    use crate::google::play::tests::{
        CONFIG_TOKEN, COOKIE_1, TERMS, TOS_TOKEN, toc, toc_with_terms, wrapper_with,
    };
    use crate::google::play::{Acceptance, TermsConsent};
    use crate::keychain::{Key, MemoryStore};

    fn delivery_path() -> String {
        format!("delivery?doc={PACKAGE}&ot=1&vc={VERSION_CODE}&fdcf=1&fdcf=2")
    }

    /// Setup for a device with a stored device config token, which `toc` sends; `toc` answers `toc_body`.
    fn serve_setup(google: &mut Google, toc_body: Vec<u8>) {
        google.play("GET", "userSettings", None, None).create();
        google
            .play("GET", "toc", None, Some(CONFIG_TOKEN))
            .with_body(toc_body)
            .create();
    }

    /// Setup with no terms asked, then a mock for the one `delivery` request bmac sends, with upstream's query
    /// and headers: the toc cookie, and no device config token although one is stored.
    fn serving_delivery(google: &mut Google) -> mockito::Mock {
        serve_setup(google, toc(&[field(22, COOKIE_1.as_bytes())]));
        google.play("GET", &delivery_path(), Some(COOKIE_1), None)
    }

    fn ask(google: &Google) -> Result<Plan, DeliveryError> {
        let store = checked_in();
        store
            .set(Key::DeviceConfigToken, &Secret::new(CONFIG_TOKEN))
            .unwrap();
        plan(&Http::new(), &google.endpoint(), &store, VERSION_CODE)
    }

    #[test]
    fn a_plan_with_base_and_two_splits() {
        let mut google = Google::new();
        let delivery = serving_delivery(&mut google)
            .with_body(delivery_body(Some(1), Some(&offered_data())))
            .expect(1)
            .create();

        let plan = ask(&google).unwrap();

        delivery.assert();
        google.accept.assert();
        assert_offered_plan(&plan);
        assert_eq!(plan.http_origins(), [google.server.url()]);
        assert_hides_delivery_secrets(&format!("{plan:?}"));
    }

    #[test]
    fn an_answer_without_app_delivery_data_is_not_offered() {
        let mut google = Google::new();
        let delivery = serving_delivery(&mut google)
            .with_body(delivery_body(Some(3), None))
            .expect(1)
            .create();

        let error = ask(&google).unwrap_err();

        delivery.assert();
        assert_eq!(error, DeliveryError::NotOffered { status: Some(3) });
    }

    #[test]
    fn a_401_refreshes_the_service_token_once_and_retries() {
        let mut google = Google::expecting_service_tokens(2);
        let refused = serving_delivery(&mut google)
            .with_status(401)
            .expect(1)
            .create();
        let delivery = google
            .play("GET", &delivery_path(), Some(COOKIE_1), None)
            .with_body(delivery_body(Some(1), Some(&offered_data())))
            .expect(1)
            .create();

        let plan = ask(&google).unwrap();

        for mock in [&refused, &delivery, &google.service_tokens, &google.accept] {
            mock.assert();
        }
        assert_offered_plan(&plan);
    }

    #[test]
    fn terms_required_stop_before_delivery_and_accept_nothing() {
        let mut google = Google::new();
        serve_setup(&mut google, toc_with_terms(COOKIE_1));
        let delivery = google
            .server
            .mock("GET", Matcher::Regex("delivery".into()))
            .expect(0)
            .create();

        let error = ask(&google).unwrap_err();

        assert_eq!(error, DeliveryError::Setup(PlayError::TermsNotAccepted));
        assert_eq!(
            error.to_string(),
            "Google Play terms not accepted: run \"bmac google terms\" to read them"
        );
        delivery.assert();
        google.accept.assert();
    }

    /// A device that has run setup once: it holds the toc cookie, and every Play request sends it.
    fn set_up() -> MemoryStore {
        let store = checked_in();
        store.set(Key::TocCookie, &Secret::new(COOKIE_1)).unwrap();
        store
    }

    /// The real `toc` keeps sending the same terms and token after `acceptTos` succeeded (found at T-023).
    #[test]
    fn terms_google_repeats_after_their_acceptance_let_the_plan_proceed_with_one_accept_tos() {
        let mut google = Google::expecting_service_tokens(2);
        google
            .play("GET", "userSettings", Some(COOKIE_1), None)
            .create();
        let tocs = google
            .play("GET", "toc", Some(COOKIE_1), None)
            .with_body(toc_with_terms(COOKIE_1))
            .expect(2)
            .create();
        let accept = google
            .accept_once()
            .with_body(wrapper_with(22, &[]))
            .create();
        let delivery = google
            .play("GET", &delivery_path(), Some(COOKIE_1), None)
            .with_body(delivery_body(Some(1), Some(&offered_data())))
            .expect(1)
            .create();
        let store = set_up();

        let accepted = google.accept_shown(&store, TERMS, TermsConsent::from_user_action);
        let plan = plan(&Http::new(), &google.endpoint(), &store, VERSION_CODE);

        assert_eq!(accepted, Ok(Acceptance::Accepted));
        assert_offered_plan(&plan.unwrap());
        for mock in [
            &tocs,
            &accept,
            &delivery,
            &google.service_tokens,
            &google.accept,
        ] {
            mock.assert();
        }
    }

    #[test]
    fn terms_google_changes_after_an_acceptance_stop_the_plan_again() {
        let mut google = Google::expecting_service_tokens(2);
        google
            .play("GET", "userSettings", Some(COOKIE_1), None)
            .create();
        google
            .play("GET", "toc", Some(COOKIE_1), None)
            .with_body(toc_with_terms(COOKIE_1))
            .expect(1)
            .create();
        let changed = google
            .play("GET", "toc", Some(COOKIE_1), None)
            .with_body(toc(&[
                field(3, CHANGED_TERMS.as_bytes()),
                field(7, TOS_TOKEN.as_bytes()),
                field(22, COOKIE_1.as_bytes()),
            ]))
            .expect(1)
            .create();
        let accept = google
            .accept_once()
            .with_body(wrapper_with(22, &[]))
            .create();
        let delivery = google
            .server
            .mock("GET", Matcher::Regex("delivery".into()))
            .expect(0)
            .create();
        let store = set_up();

        let accepted = google.accept_shown(&store, TERMS, TermsConsent::from_user_action);
        let plan = plan(&Http::new(), &google.endpoint(), &store, VERSION_CODE);

        assert_eq!(accepted, Ok(Acceptance::Accepted));
        assert_eq!(
            plan.unwrap_err(),
            DeliveryError::Setup(PlayError::TermsNotAccepted)
        );
        for mock in [
            &changed,
            &accept,
            &delivery,
            &google.service_tokens,
            &google.accept,
        ] {
            mock.assert();
        }
    }
}
