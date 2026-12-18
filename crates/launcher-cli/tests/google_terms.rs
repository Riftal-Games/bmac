//! Runs `bmac google terms` against a mock Google, with the in-memory store seeded with fake values.
//!
//! Debug builds only, as in `google.rs`: a release binary ignores the store and endpoint overrides.
#![cfg(debug_assertions)]

use std::path::PathBuf;
use std::process::{Command, Output};

use mockito::{Matcher, Mock, ServerGuard};

const TERMS: &str = "<p>Fake Play terms for tests</p>";
/// `shasum -a 256` of [`TERMS`].
const TERMS_SHA256: &str = "b4b1c245204c0252959ae1cba867d48f30bd2c3b83c25048f6e431976ea24d41";
const TOS_TOKEN: &str = "fake-tos-token-for-tests";
const MARKET_AUTH: &str = "fake-androidmarket-auth-for-tests";
const SEED: &str = "account_token=fake-account-token-for-tests\nemail=player@example.test\n\
                    android_id=feedfacecafebeef\ncheckin_consistency_token=fake-consistency-for-tests\n";

fn varint(mut value: usize, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A length-delimited protobuf field.
fn field(tag: usize, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(tag << 3 | 2, &mut out);
    varint(value.len(), &mut out);
    out.extend_from_slice(value);
    out
}

/// A `ResponseWrapper` whose `payload.tocResponse` holds `toc`.
fn toc(toc: &[u8]) -> Vec<u8> {
    field(1, &field(6, toc))
}

fn toc_with_terms() -> Vec<u8> {
    toc(&[field(3, TERMS.as_bytes()), field(7, TOS_TOKEN.as_bytes())].concat())
}

struct Google {
    server: ServerGuard,
    /// Counts every `acceptTos` request, whatever it carries.
    accept: Mock,
}

impl Google {
    fn serving(toc_body: Vec<u8>) -> Self {
        Self::serving_in_turn(vec![toc_body])
    }

    /// Answers each `toc` with the next body, and with the last one from then on.
    fn serving_in_turn(toc_bodies: Vec<Vec<u8>>) -> Self {
        let mut server = mockito::Server::new();
        server
            .mock("POST", "/auth")
            .with_body(format!("Auth={MARKET_AUTH}\n"))
            .create();
        server.mock("GET", "/fdfe/userSettings").create();
        let last = toc_bodies.len() - 1;
        for (index, body) in toc_bodies.into_iter().enumerate() {
            let toc = server.mock("GET", "/fdfe/toc").with_body(body);
            if index < last { toc.expect(1) } else { toc }.create();
        }
        let accept = server
            .mock("POST", Matcher::Regex("acceptTos".into()))
            .expect(0)
            .create();
        Self { server, accept }
    }

    fn bmac(&self, name: &str, args: &[&str]) -> Output {
        self.bmac_seeded(name, SEED, args)
    }

    fn bmac_seeded(&self, name: &str, items: &str, args: &[&str]) -> Output {
        let seed = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.seed"));
        std::fs::write(&seed, items).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_bmac"))
            .args(["google", "terms"])
            .args(args)
            .env("BMAC_TOKEN_STORE", "memory")
            .env("BMAC_TOKEN_STORE_SEED", &seed)
            .env("BMAC_GOOGLE_BASE_URL", self.server.url())
            .output()
            .expect("run bmac");
        let all = format!("{}{}", text(&output.stdout), text(&output.stderr));
        for secret in [
            TOS_TOKEN,
            MARKET_AUTH,
            "fake-account",
            "feedface",
            "example.test",
        ] {
            assert!(!all.contains(secret), "{secret:?} leaked: {all}");
        }
        output
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn terms_prints_the_terms_and_how_to_accept_and_accepts_nothing() {
    let google = Google::serving(toc_with_terms());
    let output = google.bmac("terms_prints", &[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        text(&output.stdout),
        format!(
            "terms: Google asks you to accept the Google Play terms\n{TERMS}\n\
             Run \"bmac google terms --accept\" to accept\n"
        )
    );
    google.accept.assert();
}

#[test]
fn terms_accept_with_nothing_asked_prints_nothing_to_accept_and_sends_nothing() {
    let google = Google::serving(toc(&[]));
    let output = google.bmac("nothing_to_accept", &["--accept"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(text(&output.stdout), "nothing to accept\n");
    google.accept.assert();
}

#[test]
fn terms_accept_shows_the_terms_then_accepts_them_once_with_marketing_off() {
    let mut google = Google::serving(toc_with_terms());
    let accept = google
        .server
        .mock("POST", "/fdfe/acceptTos")
        .match_body(format!("toscme=false&tost={TOS_TOKEN}").as_str())
        .with_body(field(1, &field(22, &[])))
        .expect(1)
        .create();
    let output = google.bmac("accept", &["--accept"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        text(&output.stdout),
        format!(
            "terms: Google asks you to accept the Google Play terms\n{TERMS}\nterms accepted\n"
        )
    );
    accept.assert();
    google.accept.assert();
}

#[test]
fn a_failed_accept_reports_the_error_after_the_terms_were_shown() {
    let mut google = Google::serving(toc_with_terms());
    let accept = google
        .server
        .mock("POST", "/fdfe/acceptTos")
        .with_status(403)
        .expect(1)
        .create();
    let output = google.bmac("accept_fails", &["--accept"]);
    assert!(!output.status.success(), "{output:?}");
    assert!(text(&output.stdout).contains(TERMS), "{output:?}");
    assert_eq!(
        text(&output.stderr),
        "bmac: accepting the Google Play terms failed: the server answered HTTP 403\n"
    );
    accept.assert();
}

#[test]
fn terms_that_change_after_they_were_printed_are_not_accepted() {
    let later = toc(&[
        field(3, b"<p>Other fake terms</p>"),
        field(7, TOS_TOKEN.as_bytes()),
    ]
    .concat());
    let google = Google::serving_in_turn(vec![toc_with_terms(), later]);
    let output = google.bmac("changed", &["--accept"]);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(
        text(&output.stdout),
        format!("terms: Google asks you to accept the Google Play terms\n{TERMS}\n")
    );
    assert_eq!(
        text(&output.stderr),
        "bmac: accepting the Google Play terms failed: Google asks for other terms than the ones shown, so \
         nothing was sent\n"
    );
    google.accept.assert();
}

/// Google's `toc` keeps sending terms after they were accepted; the stored hash says which ones were.
#[test]
fn terms_accepted_before_show_as_accepted_though_google_still_sends_them() {
    let google = Google::serving(toc_with_terms());
    let seed = format!("{SEED}accepted_terms={TERMS_SHA256}\n");
    let cases: [(&[&str], &str); 2] = [
        (&[], "terms: accepted or not required\n"),
        (&["--accept"], "nothing to accept\n"),
    ];
    for (args, expected) in cases {
        let output = google.bmac_seeded("accepted_before", &seed, args);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(text(&output.stdout), expected, "{args:?}");
    }
    google.accept.assert();
}

#[test]
fn terms_other_than_the_accepted_ones_are_shown() {
    let google = Google::serving(toc_with_terms());
    let other = TERMS_SHA256.replace('b', "c");
    let output = google.bmac_seeded(
        "accepted_other",
        &format!("{SEED}accepted_terms={other}\n"),
        &[],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(text(&output.stdout).contains(TERMS), "{output:?}");
    google.accept.assert();
}
