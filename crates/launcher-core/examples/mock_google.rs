//! A local stand-in for every host bmac reaches while it signs in and downloads a game version, for
//! `e2e/specs/google-download.e2e.ts`: the version list, a fake Google sign-in page, auth, check-in, Play's setup,
//! terms and delivery, and two synthetic APKs from `apk::fixture`. No game file and no real token.
//!
//! The version list holds the newest version, which has a launch recipe and so is listed and offered, and an older
//! one without a recipe, which bmac hides.
//!
//! Listens on 127.0.0.1 only, on a free port, and prints `http://localhost:<port>` as its first line. Logs every
//! request to stderr as `<method> <path>`, without the query. A request meant for another host (a `CONNECT`, an
//! absolute URL or another `Host`) is answered 403 and kept as foreign, logged by its host only.
//! `GET /__mock/state` answers the log as JSON and is not logged itself. Exits when stdin closes.
//!
//! `toc` keeps sending its terms after `acceptTos`, as Google's does. `POST /__mock/change-terms`, not logged
//! either, makes it send other terms from then on.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::apk::fixture::{Encoding, Entry, Manifest, Value, zip_entries};
use launcher_core::google::play::delivery::PACKAGE;
use launcher_core::google::proto::AndroidCheckinResponse;
use launcher_core::google::proto::play::{
    AcceptTosResponse, AndroidAppDeliveryData, DeliveryResponse, HttpCookie, Payload,
    ResponseWrapper, SplitDeliveryData, TocResponse,
};
use prost::Message;
use sha2::{Digest, Sha256};

const NEWEST: (&str, u32) = ("1.26.71.1", 972607101);
const OLDER: (&str, u32) = ("1.21.60.10", 972106010);
const EMAIL: &str = "player@example.test";
const TERMS: &str = "Fake Google Play terms for bmac's E2E test.\n\nNothing here is Google's text.";
const CHANGED_TERMS: &str =
    "Changed fake Google Play terms for bmac's E2E test.\n\nNothing here is Google's text.";
const SPLIT: &str = "config.arm64_v8a";
/// The app's `devUrl` port. A sign-in page there could call bmac's commands (ADR-007 decision 4).
const DEV_PORT: u16 = 1420;

#[derive(Default)]
struct State {
    requests: Vec<String>,
    foreign: Vec<String>,
    accept_tos: u32,
    terms_changed: bool,
}

struct Mock {
    origin: String,
    hosts: [String; 2],
    apks: [Vec<u8>; 2],
    state: Mutex<State>,
}

struct Response {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

fn ok(body: impl Into<Vec<u8>>) -> Response {
    Response {
        status: 200,
        headers: Vec::new(),
        body: body.into(),
    }
}

fn status(status: u16) -> Response {
    Response { status, ..ok("") }
}

fn wrapper(payload: Payload) -> Response {
    ok(ResponseWrapper {
        payload: Some(payload),
        commands: None,
    }
    .encode_to_vec())
}

fn game_apk(split: Option<&str>, entry: Entry<'_>) -> Vec<u8> {
    let manifest = match split {
        None => Manifest::base(Encoding::Utf16).with(
            "versionName",
            true,
            Value::Str(NEWEST.0.to_owned()),
        ),
        Some(split) => Manifest::split(Encoding::Utf8, split),
    }
    .with("package", false, Value::Str(PACKAGE.to_owned()))
    .with("versionCode", true, Value::Int(NEWEST.1))
    .to_axml();
    zip_entries(&[Entry::File("AndroidManifest.xml", &manifest), entry])
}

impl Mock {
    fn new(port: u16) -> Self {
        Self {
            origin: format!("http://localhost:{port}"),
            hosts: [format!("localhost:{port}"), format!("127.0.0.1:{port}")],
            apks: [
                game_apk(None, Entry::File("assets/fake.txt", b"a fake asset")),
                game_apk(
                    Some(SPLIT),
                    Entry::File(GAME_LIBRARY, b"not a real library"),
                ),
            ],
            state: Mutex::default(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn serve(&self, stream: TcpStream) -> io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut parts = line.split_whitespace();
        let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let (mut host, mut length) = (None, 0);
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                match name.trim().to_ascii_lowercase().as_str() {
                    "host" => host = Some(value.trim().to_owned()),
                    "content-length" => length = value.trim().parse().unwrap_or(0),
                    _ => {}
                }
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        let response = self.answer(method, target, host.as_deref(), &body);
        let reason = match response.status {
            200 => "OK",
            403 => "Forbidden",
            _ => "Not Found",
        };
        let mut head = format!(
            "HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
            response.status,
            response.body.len()
        );
        for (name, value) in response.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let mut stream = stream;
        stream.write_all(head.as_bytes())?;
        stream.write_all(&response.body)
    }

    fn answer(&self, method: &str, target: &str, host: Option<&str>, body: &[u8]) -> Response {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let local =
            path.starts_with('/') && host.is_some_and(|host| self.hosts.contains(&host.to_owned()));
        if local && path == "/__mock/state" {
            let state = self.state();
            let json = serde_json::json!({
                "requests": state.requests,
                "foreign": state.foreign,
                "accept_tos": state.accept_tos,
                "newest": NEWEST.0,
                "older": OLDER.0,
                "email": EMAIL,
            });
            return ok(json.to_string());
        }
        if local && method == "POST" && path == "/__mock/change-terms" {
            self.state().terms_changed = true;
            return ok("");
        }
        let mut state = self.state();
        if !local {
            let entry = format!("{method} {}", host.unwrap_or(target));
            eprintln!("FOREIGN {entry}");
            state.foreign.push(entry);
            return status(403);
        }
        eprintln!("{method} {path}");
        state.requests.push(format!("{method} {path}"));
        match (method, path) {
            ("GET", "/versiondb/versions.arm64-v8a.json.min") => ok(format!(
                r#"[[{},"{}",0],[{},"{}",0]]"#,
                OLDER.1, OLDER.0, NEWEST.1, NEWEST.0
            )),
            ("GET", "/signin") => Response {
                headers: vec![
                    ("Content-Type", "text/html".to_owned()),
                    (
                        "Set-Cookie",
                        "oauth_token=fake-oauth-token-for-e2e; Path=/; HttpOnly".to_owned(),
                    ),
                ],
                // Ends the way Google's page does, with the `#close` fragment (ADR-007), and no user input.
                ..ok(
                    "<p>Fake Google sign-in</p><script>setTimeout(() => { location.hash = 'close'; }, 200);</script>",
                )
            },
            ("POST", "/auth") if String::from_utf8_lossy(body).contains("add_account=1") => {
                ok(format!("Token=fake-account-token\nEmail={EMAIL}\n"))
            }
            ("POST", "/auth") => ok("Auth=fake-service-token\n"),
            ("POST", "/checkin") => ok(AndroidCheckinResponse {
                time_msec: Some(1_700_000_000_000),
                android_id: Some(0xfeed_face_cafe_beef),
                security_token: Some(0x5ec),
                device_data_version_info: Some("fake-consistency-token".to_owned()),
            }
            .encode_to_vec()),
            ("GET", "/fdfe/userSettings") => ok(""),
            ("GET", "/fdfe/toc") => {
                let (terms, token) = if state.terms_changed {
                    (CHANGED_TERMS, "fake-changed-tos-token")
                } else {
                    (TERMS, "fake-tos-token")
                };
                wrapper(Payload {
                    toc_response: Some(TocResponse {
                        tos_content: Some(terms.to_owned()),
                        tos_token: Some(token.to_owned()),
                        cookie: Some("fake-toc-cookie".to_owned()),
                        ..TocResponse::default()
                    }),
                    ..Payload::default()
                })
            }
            ("POST", "/fdfe/acceptTos") => {
                state.accept_tos += 1;
                wrapper(Payload {
                    accept_tos_response: Some(AcceptTosResponse {}),
                    ..Payload::default()
                })
            }
            ("GET", "/fdfe/delivery") => wrapper(Payload {
                delivery_response: Some(self.delivery(query)),
                ..Payload::default()
            }),
            ("GET", "/apk/base.apk") => ok(self.apks[0].clone()),
            ("GET", "/apk/split.apk") => ok(self.apks[1].clone()),
            _ => status(404),
        }
    }

    /// Offers the newest version only; any other version code gets Play's "not offered" answer.
    fn delivery(&self, query: &str) -> DeliveryResponse {
        if !query
            .split('&')
            .any(|pair| pair == format!("vc={}", NEWEST.1))
        {
            return DeliveryResponse {
                status: Some(3),
                app_delivery_data: None,
            };
        }
        let sha256 = |apk: &[u8]| Some(STANDARD.encode(Sha256::digest(apk)));
        let [base, split] = &self.apks;
        DeliveryResponse {
            status: Some(1),
            app_delivery_data: Some(AndroidAppDeliveryData {
                download_size: Some(base.len() as i64),
                download_url: Some(format!("{}/apk/base.apk", self.origin)),
                download_auth_cookie: vec![HttpCookie {
                    name: Some("FakeDownload".to_owned()),
                    value: Some("fake-download-cookie".to_owned()),
                }],
                split_delivery_data: vec![SplitDeliveryData {
                    id: Some(SPLIT.to_owned()),
                    download_size: Some(split.len() as i64),
                    download_url: Some(format!("{}/apk/split.apk", self.origin)),
                    sha256: sha256(split),
                    signature: None,
                }],
                sha256: sha256(base),
                signature: None,
            }),
        }
    }
}

/// Starts serving on a background thread.
fn start() -> io::Result<Arc<Mock>> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    assert_ne!(
        port, DEV_PORT,
        "the mock must not share the app's devUrl port"
    );
    let mock = Arc::new(Mock::new(port));
    let server = Arc::clone(&mock);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(stream) => stream,
                Err(error) => {
                    eprintln!("mock: accept failed: {error}");
                    continue;
                }
            };
            let server = Arc::clone(&server);
            thread::spawn(move || {
                if let Err(error) = server.serve(stream) {
                    eprintln!("mock: serving a request failed: {error}");
                }
            });
        }
    });
    Ok(mock)
}

fn main() -> io::Result<()> {
    let mock = start()?;
    let mut stdout = io::stdout();
    writeln!(stdout, "{}", mock.origin)?;
    stdout.flush()?;
    io::copy(&mut io::stdin(), &mut io::sink())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(mock: &Mock, request: &str) -> String {
        let port = mock.origin.rsplit(':').next().unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", port.parse().unwrap())).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn requests_for_other_hosts_are_refused_and_kept_apart() {
        let mock = start().unwrap();
        for request in [
            "CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n",
            "GET http://example.com/x HTTP/1.1\r\nHost: example.com\r\n\r\n",
            "GET /signin HTTP/1.1\r\nHost: example.com\r\n\r\n",
        ] {
            assert!(raw(&mock, request).starts_with("HTTP/1.1 403"), "{request}");
        }
        let state = mock.state();
        assert_eq!(
            state.foreign,
            [
                "CONNECT example.com:443",
                "GET example.com",
                "GET example.com"
            ]
        );
        assert!(state.requests.is_empty());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn default_list_offers_the_newest_version_and_hides_the_older_one() {
        use launcher_core::compat::{self, Selection};
        use launcher_core::endpoints::Endpoints;
        use launcher_core::http::Http;
        use launcher_core::versiondb;

        let mock = start().unwrap();
        let endpoints = Endpoints {
            versiondb: format!("{}/versiondb", mock.origin),
        };
        let versions = versiondb::fetch_remote(&Http::new(), &endpoints).unwrap();
        assert_eq!(versions.len(), 2);
        let listed = compat::select(versions, Selection::ReleasesForThisMac);
        let names: Vec<&str> = listed.iter().map(|version| version.name()).collect();
        assert_eq!(names, [NEWEST.0]);
        assert!(!compat::runs_on_this_mac(OLDER.0));
    }

    /// The flow the E2E spec drives, through launcher-core alone. Plain http to the mock works in debug builds only.
    #[cfg(debug_assertions)]
    #[test]
    fn sign_in_terms_and_download_run_against_the_mock() {
        use std::sync::atomic::AtomicBool;

        use launcher_core::endpoints::{Endpoints, Google};
        use launcher_core::google::auth::Client;
        use launcher_core::google::play::delivery::{self, DeliveryError};
        use launcher_core::google::play::{
            self, AcceptError, Acceptance, PlayError, TermsConsent, TermsState,
        };
        use launcher_core::http::Http;
        use launcher_core::keychain::{Backend, Secret};
        use launcher_core::{google, install, versiondb};

        let mock = start().unwrap();
        let (http, store) = (Http::new(), Backend::Memory.open());
        let google = Google {
            base: mock.origin.clone(),
        };
        let endpoints = Endpoints {
            versiondb: format!("{}/versiondb", mock.origin),
        };
        let oauth = Secret::new("fake-oauth-token-for-e2e");
        let email = google::sign_in(&Client::new(&http, &google), &*store, &oauth).unwrap();
        assert_eq!(email, EMAIL);
        google::checkin::check_in(&http, &google, &*store).unwrap();
        assert!(matches!(
            play::setup(&http, &google, &*store).unwrap(),
            TermsState::Required { .. }
        ));
        assert!(matches!(
            delivery::plan(&http, &google, &*store, NEWEST.1.into()),
            Err(DeliveryError::Setup(PlayError::TermsNotAccepted))
        ));
        assert_eq!(mock.state().accept_tos, 0);
        let accepted = play::accept_shown_terms(
            &http,
            &google,
            &*store,
            TERMS,
            TermsConsent::from_user_action,
        );
        assert_eq!(accepted.unwrap(), Acceptance::Accepted);
        assert_eq!(mock.state().accept_tos, 1);

        let code = versiondb::code_of(&http, &endpoints, NEWEST.0).unwrap();
        /// Deletes the data folder when the test ends, whether it passes or panics.
        struct TempDir(std::path::PathBuf);
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let temp =
            TempDir(std::env::temp_dir().join(format!("bmac-mock-google-{}", std::process::id())));
        let data = &temp.0;
        let _ = std::fs::remove_dir_all(data);
        let installed = install::download_version(
            &http,
            &google,
            &*store,
            data,
            NEWEST.0,
            code,
            &mut |_| {},
            &AtomicBool::new(false),
        );
        let folder = installed.unwrap();
        assert_eq!(folder, data.join("versions").join(NEWEST.0));
        assert!(folder.join(GAME_LIBRARY).is_file());

        // The toc still sends the accepted terms; only other terms are asked for again.
        assert_eq!(
            play::setup(&http, &google, &*store).unwrap(),
            TermsState::NotRequired
        );
        let change = format!(
            "POST /__mock/change-terms HTTP/1.1\r\nHost: {}\r\nContent-Length: 0\r\n\r\n",
            mock.hosts[0]
        );
        assert!(raw(&mock, &change).starts_with("HTTP/1.1 200"));
        assert_eq!(
            play::setup(&http, &google, &*store).unwrap(),
            TermsState::Required {
                content: CHANGED_TERMS.to_owned(),
                marketing_checkbox_text: None,
            }
        );
        assert!(matches!(
            delivery::plan(&http, &google, &*store, NEWEST.1.into()),
            Err(DeliveryError::Setup(PlayError::TermsNotAccepted))
        ));
        let stale = play::accept_shown_terms(
            &http,
            &google,
            &*store,
            TERMS,
            TermsConsent::from_user_action,
        );
        assert_eq!(stale, Err(AcceptError(PlayError::TermsChanged)));
        let state = mock.state();
        assert_eq!(state.accept_tos, 1);
        assert!(!state.requests.iter().any(|line| line.contains("__mock")));
        assert!(state.foreign.is_empty());
    }
}
