//! Runs `bmac versions check` against one mock server that serves both the versiondb list and Google, with the
//! in-memory store seeded with fake values.
//!
//! Debug builds only: a release binary ignores the store and endpoint overrides.
#![cfg(debug_assertions)]

use std::path::PathBuf;
use std::process::{Command, Output};

use mockito::{Matcher, Mock, ServerGuard};

const LIST: &str = r#"[[972107003,"1.21.70.03",0],[972107201,"1.21.72.01",0]]"#;
const DELIVERY: &str = "/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc=972107201&fdcf=1&fdcf=2";
const MARKET_AUTH: &str = "fake-androidmarket-auth-for-tests";
const URL: &str = "https://play.example.test/fake-apk-url-for-tests";
const COOKIE: &str = "fake-download-cookie-for-tests";
const SEED: &str = "account_token=fake-account-token-for-tests\nemail=player@example.test\n\
                    android_id=feedfacecafebeef\ncheckin_consistency_token=fake-consistency-for-tests\n";

fn varint(mut value: usize, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn field(tag: usize, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(tag << 3 | 2, &mut out);
    varint(value.len(), &mut out);
    out.extend_from_slice(value);
    out
}

fn int(tag: usize, value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    varint(tag << 3, &mut out);
    varint(value, &mut out);
    out
}

/// A `ResponseWrapper` whose payload holds `message` at `tag`.
fn wrapper(tag: usize, message: &[u8]) -> Vec<u8> {
    field(1, &field(tag, message))
}

/// `deliveryResponse` [21]: a base of 2 MB and one split of 1.5 MB, sharing one download cookie.
fn offered() -> Vec<u8> {
    let split = [
        field(1, b"config.arm64_v8a"),
        int(2, 1_500_000),
        field(5, URL.as_bytes()),
    ]
    .concat();
    let data = [
        int(1, 2_000_000),
        field(3, URL.as_bytes()),
        field(
            5,
            &[field(1, b"Fake"), field(2, COOKIE.as_bytes())].concat(),
        ),
        field(15, &split),
    ]
    .concat();
    wrapper(21, &field(2, &data))
}

struct Google {
    server: ServerGuard,
    /// Counts every `acceptTos` request; none is expected.
    accept: Mock,
}

impl Google {
    fn serving(toc: Vec<u8>) -> Self {
        let mut server = mockito::Server::new();
        server
            .mock("GET", "/versions.arm64-v8a.json.min")
            .with_body(LIST)
            .create();
        server
            .mock("POST", "/auth")
            .with_body(format!("Auth={MARKET_AUTH}\n"))
            .create();
        server.mock("GET", "/fdfe/userSettings").create();
        server.mock("GET", "/fdfe/toc").with_body(toc).create();
        let accept = server
            .mock("POST", Matcher::Regex("acceptTos".into()))
            .expect(0)
            .create();
        Self { server, accept }
    }

    fn bmac(&self, test: &str, name: &str) -> Output {
        let seed = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("check_{test}.seed"));
        std::fs::write(&seed, SEED).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_bmac"))
            .args(["versions", "check", name])
            .env("BMAC_TOKEN_STORE", "memory")
            .env("BMAC_TOKEN_STORE_SEED", &seed)
            .env("BMAC_GOOGLE_BASE_URL", self.server.url())
            .env("BMAC_VERSIONDB_URL", self.server.url())
            .output()
            .expect("run bmac");
        let all = format!("{}{}", text(&output.stdout), text(&output.stderr));
        for secret in [
            MARKET_AUTH,
            URL,
            COOKIE,
            "Fake=",
            "fake-",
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

fn no_terms() -> Vec<u8> {
    wrapper(6, &[])
}

#[test]
fn check_asks_play_for_the_code_of_the_named_version_and_prints_the_plan() {
    let mut google = Google::serving(no_terms());
    let delivery = google
        .server
        .mock("GET", DELIVERY)
        .with_body(offered())
        .expect(1)
        .create();
    let output = google.bmac("plan", "1.21.72.01");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        text(&output.stdout),
        "licensed: yes, 1 base + 1 split, 3.5 MB\n"
    );
    delivery.assert();
    google.accept.assert();
}

#[test]
fn check_refuses_a_name_not_in_the_version_list_and_asks_google_nothing() {
    let mut google = Google::serving(no_terms());
    let play = google
        .server
        .mock("GET", Matcher::Regex("^/fdfe/".into()))
        .expect(0)
        .create();
    let output = google.bmac("unknown", "1.21.72");
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(text(&output.stdout), "");
    assert_eq!(
        text(&output.stderr),
        "bmac: \"1.21.72\" is not in the version list; \"bmac versions remote --all\" lists them\n"
    );
    play.assert();
}

#[test]
fn check_with_terms_not_accepted_fails_with_the_terms_message_and_accepts_nothing() {
    let toc = wrapper(
        6,
        &[field(3, b"<p>Fake terms</p>"), field(7, b"fake-tos-token")].concat(),
    );
    let mut google = Google::serving(toc);
    let delivery = google.server.mock("GET", DELIVERY).expect(0).create();
    let output = google.bmac("terms", "1.21.72.01");
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(
        text(&output.stderr),
        "bmac: Google Play terms not accepted: run \"bmac google terms\" to read them\n"
    );
    delivery.assert();
    google.accept.assert();
}

#[test]
fn check_when_play_offers_no_download_says_why_and_fails() {
    let mut google = Google::serving(no_terms());
    google
        .server
        .mock("GET", DELIVERY)
        .with_body(wrapper(21, &int(1, 3)))
        .create();
    let output = google.bmac("not_offered", "1.21.72.01");
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(
        text(&output.stdout),
        "licensed: no, Google Play offers no download of this version to this account: the account does not \
         own the game, or this version is not offered to it (status 3)\n"
    );
}
