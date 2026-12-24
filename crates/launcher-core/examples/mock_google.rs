//! A local stand-in for every host bmac reaches while it signs in and downloads a game version, for the E2E specs:
//! the version list, a fake Google sign-in page, auth, check-in, Play's setup, terms and delivery, synthetic APKs
//! from `apk::fixture`, and the launch files the newest version's recipe needs. No game file and no real token.
//!
//! The version list holds the newest version, which has a launch recipe and so is listed and offered, and an older
//! one without a recipe, which bmac hides. Delivery also offers 1.26.0.2, whose native split the recipe reads
//! `libmaesdk.so` out of: a fixture library and a 20 MB padding entry, stored, so only ranged reads keep the
//! transfer small. `/apk/` answers `Range` with `206`.
//!
//! The launch files are fixtures too: a PlayFab-like zip, a graphics zip with the four `mvk-angle` files, and a mod
//! file, under `/launch-files/`. `GET /__mock/launch-sources` answers a `BMAC_LAUNCH_SOURCES` file for them and
//! `GET /__mock/launch-hashes` the `BMAC_LAUNCH_HASHES` lines for every file a download places, the substitute
//! library included; a debug build checks the fixtures against those.
//!
//! Listens on 127.0.0.1 only, on a free port, and prints `http://localhost:<port>` as its first line. Logs every
//! request to stderr as `<method> <path>`, without the query, and a ranged one under `/apk/` with its `Range`
//! value after it. A request meant for another host (a `CONNECT`, an absolute URL or another `Host`) is answered
//! 403 and kept as foreign, logged by its host only. `GET /__mock/state` answers the log as JSON; it and the two
//! launch-file answers are not logged. Exits when stdin closes.
//!
//! `toc` keeps sending its terms after `acceptTos`, as Google's does. `POST /__mock/change-terms`, not logged
//! either, makes it send other terms from then on.
//!
//! `POST /__mock/sign-apk` answers the APK in its body with a signature added, and `GET /__mock/apk-signer` the SHA-256
//! of the certificate, for a debug build's `BMAC_TRUSTED_APK_SIGNER`. The key is made at the start and is another one
//! each time. Neither is logged.
//!
//! `POST /__mock/hold/<path>`, not logged either, keeps every `GET /<path>` unanswered until
//! `POST /__mock/release/<path>`. A held request is logged when it arrives.

use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::apk::fixture::{Encoding, Entry, KeyKind, Manifest, Signer, Value, zip_entries};
use launcher_core::google::play::delivery::PACKAGE;
use launcher_core::google::proto::AndroidCheckinResponse;
use launcher_core::google::proto::play::{
    AcceptTosResponse, AndroidAppDeliveryData, DeliveryResponse, HttpCookie, Payload,
    ResponseWrapper, SplitDeliveryData, TocResponse,
};
use launcher_core::launch::{LAUNCH_FILES_DIR, REQUIRED_LAUNCH_FILES, SUBSTITUTES_DIR};
use prost::Message;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const NEWEST: (&str, u32) = ("1.26.71.1", 972607101);
const OLDER: (&str, u32) = ("1.21.60.10", 972106010);
/// The version the newest one's recipe takes `libmaesdk.so` from. Offered by delivery, not in the version list.
const SUBSTITUTE: (&str, u32) = ("1.26.0.2", 972600002);
const EMAIL: &str = "player@example.test";
const TERMS: &str = "Fake Google Play terms for bmac's E2E test.\n\nNothing here is Google's text.";
const CHANGED_TERMS: &str =
    "Changed fake Google Play terms for bmac's E2E test.\n\nNothing here is Google's text.";
const SPLIT: &str = "config.arm64_v8a";
/// The app's `devUrl` port. A sign-in page there could call bmac's commands (ADR-007 decision 4).
const DEV_PORT: u16 = 1420;

const NEWEST_BASE: &str = "base.apk";
const NEWEST_SPLIT: &str = "split.apk";
const SUBSTITUTE_BASE: &str = "1.26.0.2-base.apk";
const SUBSTITUTE_SPLIT: &str = "1.26.0.2-split.apk";
const MAESDK: &str = "libmaesdk.so";
/// The padding entry's size in the substitute's split: far more than a download of the library alone should read.
const PADDING: usize = 20 * 1024 * 1024;

const PLAYFAB_ZIP: &str = "playfab.zip";
const GRAPHICS_ZIP: &str = "mvk-angle.zip";
const GRAPHICS_FOLDER: &str = "mvk-angle";
const MOD_FILE: &str = "libmcpelauncher-updates.so";

#[derive(Default)]
struct State {
    requests: Vec<String>,
    foreign: Vec<String>,
    accept_tos: u32,
    terms_changed: bool,
    /// Paths whose `GET`s wait.
    held: HashSet<String>,
}

/// A file `/apk/<name>` serves, with its sha256 as Play's delivery gives it.
struct Apk {
    name: &'static str,
    bytes: Vec<u8>,
    sha256: String,
}

impl Apk {
    fn new(name: &'static str, bytes: Vec<u8>) -> Self {
        let sha256 = STANDARD.encode(Sha256::digest(&bytes));
        Self {
            name,
            bytes,
            sha256,
        }
    }
}

/// One version's delivery: its base APK and its native split.
struct Delivery {
    code: u32,
    base: Apk,
    split: Apk,
}

struct Mock {
    origin: String,
    hosts: [String; 2],
    deliveries: [Delivery; 2],
    /// Served under `/launch-files/`, by name.
    launch_files: Vec<(&'static str, Vec<u8>)>,
    launch_sources: String,
    launch_hashes: String,
    apk_signer: Signer,
    state: Mutex<State>,
    /// Notified when a path leaves [`State::held`].
    released: Condvar,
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

/// `bytes`, or the part of it `range` asks for with `206`. Takes one `bytes=<first>-[<last>]` span, as bmac sends;
/// anything else, or a span starting past the end, gets `416`.
fn ranged(bytes: &[u8], range: Option<&str>) -> Response {
    let Some(range) = range else {
        return ok(bytes.to_vec());
    };
    let total = bytes.len();
    let span = range
        .strip_prefix("bytes=")
        .and_then(|span| span.split_once('-'))
        .and_then(|(first, last)| {
            let first: usize = first.parse().ok()?;
            let end = total.checked_sub(1)?;
            let last = match last {
                "" => end,
                last => last.parse::<usize>().ok()?.min(end),
            };
            (first <= last).then_some((first, last))
        });
    match span {
        Some((first, last)) => Response {
            status: 206,
            headers: vec![("Content-Range", format!("bytes {first}-{last}/{total}"))],
            body: bytes[first..=last].to_vec(),
        },
        None => Response {
            status: 416,
            headers: vec![("Content-Range", format!("bytes */{total}"))],
            body: Vec::new(),
        },
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn game_apk(version: (&str, u32), split: Option<&str>, entry: Entry<'_>) -> Vec<u8> {
    let manifest = match split {
        None => Manifest::base(Encoding::Utf16).with(
            "versionName",
            true,
            Value::Str(version.0.to_owned()),
        ),
        Some(split) => Manifest::split(Encoding::Utf8, split),
    }
    .with("package", false, Value::Str(PACKAGE.to_owned()))
    .with("versionCode", true, Value::Int(version.1))
    .to_axml();
    zip_entries(&[Entry::File("AndroidManifest.xml", &manifest), entry])
}

/// The substitute version's native split. Stored, not deflated, as a real split stores its libraries: deflated, the
/// zero padding would shrink to a few kilobytes and a whole-file download would pass for a ranged one.
fn substitute_split(maesdk: &[u8]) -> Vec<u8> {
    let manifest = Manifest::split(Encoding::Utf8, SPLIT)
        .with("package", false, Value::Str(PACKAGE.to_owned()))
        .with("versionCode", true, Value::Int(SUBSTITUTE.1))
        .to_axml();
    let library = format!("lib/arm64-v8a/{MAESDK}");
    let padding = vec![0; PADDING];
    let entries: [(&str, &[u8]); 3] = [
        ("AndroidManifest.xml", &manifest),
        (&library, maesdk),
        ("assets/padding.bin", &padding),
    ];
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in entries {
        writer
            .start_file(name, options)
            .expect("start an in-memory zip entry");
        writer
            .write_all(bytes)
            .expect("write an in-memory zip entry");
    }
    writer
        .finish()
        .expect("finish an in-memory zip")
        .into_inner()
}

/// The launch files the mock serves, the `BMAC_LAUNCH_SOURCES` table for them, and the `BMAC_LAUNCH_HASHES` lines
/// for each file they and `maesdk` yield.
fn launch_files(origin: &str, maesdk: &[u8]) -> (Vec<(&'static str, Vec<u8>)>, String, String) {
    let playfab_file = "mods/patches/libPlayFabMultiplayer.so";
    let playfab = b"fixture PlayFab library for bmac's E2E test, not a real one".to_vec();
    let graphics: Vec<(&str, Vec<u8>)> = REQUIRED_LAUNCH_FILES
        .into_iter()
        .filter(|file| file.starts_with("mvk-angle/"))
        .map(|file| {
            let bytes = format!("fixture {file} for bmac's E2E test, not a real one");
            (file, bytes.into_bytes())
        })
        .collect();
    let mod_file = "mods/libmcpelauncher-updates.so";
    let mod_bytes = b"fixture compatibility mod for bmac's E2E test, not a real one".to_vec();

    let playfab_zip = zip_entries(&[
        Entry::Dir("bin/arm64-v8a/"),
        Entry::File("bin/arm64-v8a/libPlayFabMultiplayer.so", &playfab),
        Entry::File(
            "bin/armeabi-v7a/libPlayFabMultiplayer.so",
            b"fixture 32-bit PlayFab library, which bmac never reads",
        ),
    ]);
    let mut graphics_entries: Vec<Entry<'_>> = graphics
        .iter()
        .map(|(file, bytes)| Entry::File(file, bytes))
        .collect();
    graphics_entries.push(Entry::File(
        "__MACOSX/mvk-angle/._libEGL.dylib",
        b"fixture resource fork, which bmac never reads",
    ));
    let graphics_zip = zip_entries(&graphics_entries);

    let archive = |name: &str, bytes: &[u8]| {
        serde_json::json!({
            "name": name,
            "url": format!("{origin}/launch-files/{name}"),
            "size": bytes.len(),
            "sha256": hex(&Sha256::digest(bytes)),
        })
    };
    let mut playfab_source = archive(PLAYFAB_ZIP, &playfab_zip);
    playfab_source["entries"] = serde_json::json!([
        { "entry": "bin/arm64-v8a/libPlayFabMultiplayer.so", "file": playfab_file },
    ]);
    let mut graphics_source = archive(GRAPHICS_ZIP, &graphics_zip);
    graphics_source["folder"] = GRAPHICS_FOLDER.into();
    graphics_source["entries"] = graphics
        .iter()
        .map(|(file, _)| serde_json::json!({ "entry": file, "file": file }))
        .collect();
    let mut mod_source = archive(MOD_FILE, &mod_bytes);
    mod_source["file"] = mod_file.into();
    let sources = serde_json::json!([playfab_source, graphics_source, mod_source]).to_string();

    let substitute = format!("{SUBSTITUTES_DIR}/{}/{MAESDK}", SUBSTITUTE.0);
    let placed = [(playfab_file, playfab.as_slice()), (mod_file, &mod_bytes)]
        .into_iter()
        .chain(
            graphics
                .iter()
                .map(|(file, bytes)| (*file, bytes.as_slice())),
        )
        .chain([(substitute.as_str(), maesdk)]);
    let hashes = placed
        .map(|(file, bytes)| {
            format!(
                "{}  {LAUNCH_FILES_DIR}/{file}\n",
                hex(&Sha256::digest(bytes))
            )
        })
        .collect();

    let served = vec![
        (PLAYFAB_ZIP, playfab_zip),
        (GRAPHICS_ZIP, graphics_zip),
        (MOD_FILE, mod_bytes),
    ];
    (served, sources, hashes)
}

impl Mock {
    fn new(port: u16) -> Self {
        let origin = format!("http://localhost:{port}");
        let maesdk = b"fixture libmaesdk.so for bmac's E2E test, not a real one";
        let (launch_files, launch_sources, launch_hashes) = launch_files(&origin, maesdk);
        Self {
            hosts: [format!("localhost:{port}"), format!("127.0.0.1:{port}")],
            deliveries: [
                Delivery {
                    code: NEWEST.1,
                    base: Apk::new(
                        NEWEST_BASE,
                        game_apk(
                            NEWEST,
                            None,
                            Entry::File("assets/fake.txt", b"a fake asset"),
                        ),
                    ),
                    split: Apk::new(
                        NEWEST_SPLIT,
                        game_apk(
                            NEWEST,
                            Some(SPLIT),
                            Entry::File(GAME_LIBRARY, b"not a real library"),
                        ),
                    ),
                },
                Delivery {
                    code: SUBSTITUTE.1,
                    base: Apk::new(
                        SUBSTITUTE_BASE,
                        game_apk(
                            SUBSTITUTE,
                            None,
                            Entry::File("assets/fake.txt", b"a fake asset"),
                        ),
                    ),
                    split: Apk::new(SUBSTITUTE_SPLIT, substitute_split(maesdk)),
                },
            ],
            launch_files,
            launch_sources,
            launch_hashes,
            apk_signer: Signer::new(KeyKind::P256),
            origin,
            state: Mutex::default(),
            released: Condvar::new(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn apk(&self, name: &str) -> Option<&Apk> {
        self.deliveries
            .iter()
            .flat_map(|delivery| [&delivery.base, &delivery.split])
            .find(|apk| apk.name == name)
    }

    fn serve(&self, stream: TcpStream) -> io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut parts = line.split_whitespace();
        let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let (mut host, mut range, mut length) = (None, None, 0);
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                match name.trim().to_ascii_lowercase().as_str() {
                    "host" => host = Some(value.trim().to_owned()),
                    "range" => range = Some(value.trim().to_owned()),
                    "content-length" => length = value.trim().parse().unwrap_or(0),
                    _ => {}
                }
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        let response = self.answer(method, target, host.as_deref(), range.as_deref(), &body);
        let reason = match response.status {
            200 => "OK",
            206 => "Partial Content",
            403 => "Forbidden",
            416 => "Range Not Satisfiable",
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

    fn answer(
        &self,
        method: &str,
        target: &str,
        host: Option<&str>,
        range: Option<&str>,
        body: &[u8],
    ) -> Response {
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
        if local && method == "POST" {
            if let Some(file) = path.strip_prefix("/__mock/hold") {
                self.state().held.insert(file.to_owned());
                return ok("");
            }
            if let Some(file) = path.strip_prefix("/__mock/release") {
                self.state().held.remove(file);
                self.released.notify_all();
                return ok("");
            }
        }
        if local && method == "POST" && path == "/__mock/sign-apk" {
            return ok(self.apk_signer.sign(body));
        }
        if local && method == "GET" && path == "/__mock/apk-signer" {
            return ok(self.apk_signer.fingerprint().to_string());
        }
        if local && method == "GET" && path == "/__mock/launch-sources" {
            return ok(self.launch_sources.clone());
        }
        if local && method == "GET" && path == "/__mock/launch-hashes" {
            return ok(self.launch_hashes.clone());
        }
        let mut state = self.state();
        if !local {
            let entry = format!("{method} {}", host.unwrap_or(target));
            eprintln!("FOREIGN {entry}");
            state.foreign.push(entry);
            return status(403);
        }
        let apk = path.strip_prefix("/apk/");
        let logged = match range {
            Some(range) if apk.is_some() => format!("{method} {path} {range}"),
            _ => format!("{method} {path}"),
        };
        eprintln!("{logged}");
        state.requests.push(logged);
        if method == "GET" {
            state = self
                .released
                .wait_while(state, |state| state.held.contains(path))
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(apk) = apk.and_then(|name| self.apk(name)) {
                return ranged(&apk.bytes, range);
            }
            let launch_file = path
                .strip_prefix("/launch-files/")
                .and_then(|name| self.launch_files.iter().find(|(served, _)| *served == name));
            if let Some((_, bytes)) = launch_file {
                return ok(bytes.clone());
            }
        }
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
            _ => status(404),
        }
    }

    /// Offers the newest version and the substitute's; any other version code gets Play's "not offered" answer.
    fn delivery(&self, query: &str) -> DeliveryResponse {
        let asked = |code: u32| query.split('&').any(|pair| pair == format!("vc={code}"));
        let Some(Delivery { base, split, .. }) =
            self.deliveries.iter().find(|delivery| asked(delivery.code))
        else {
            return DeliveryResponse {
                status: Some(3),
                app_delivery_data: None,
            };
        };
        let url = |apk: &Apk| Some(format!("{}/apk/{}", self.origin, apk.name));
        DeliveryResponse {
            status: Some(1),
            app_delivery_data: Some(AndroidAppDeliveryData {
                download_size: Some(base.bytes.len() as i64),
                download_url: url(base),
                download_auth_cookie: vec![HttpCookie {
                    name: Some("FakeDownload".to_owned()),
                    value: Some("fake-download-cookie".to_owned()),
                }],
                split_delivery_data: vec![SplitDeliveryData {
                    id: Some(SPLIT.to_owned()),
                    download_size: Some(split.bytes.len() as i64),
                    download_url: url(split),
                    sha256: Some(split.sha256.clone()),
                    signature: None,
                }],
                sha256: Some(base.sha256.clone()),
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

    #[test]
    fn an_apk_it_signs_is_signed_with_the_certificate_it_names() {
        use launcher_core::apk::signature;

        let mock = start().unwrap();
        let host = &mock.hosts[0];
        let apk = game_apk(NEWEST, None, Entry::File("assets/a", b"{}"));
        let mut request = format!(
            "POST /__mock/sign-apk HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n",
            apk.len()
        )
        .into_bytes();
        request.extend(apk);
        let mut stream = TcpStream::connect(host).unwrap();
        stream.write_all(&request).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let body = answer.windows(4).position(|at| at == b"\r\n\r\n").unwrap() + 4;

        let path = std::env::temp_dir().join(format!("bmac-mock-signed-{}", std::process::id()));
        std::fs::write(&path, &answer[body..]).unwrap();
        let signer = signature::signer(&path);
        std::fs::remove_file(&path).unwrap();
        let named = raw(
            &mock,
            &format!("GET /__mock/apk-signer HTTP/1.1\r\nHost: {host}\r\n\r\n"),
        );
        assert!(named.ends_with(&format!("\r\n\r\n{}", signer.unwrap())));
        assert!(mock.state().requests.is_empty());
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

    /// The body of a local `GET path`, which must answer 200.
    fn body(mock: &Mock, path: &str) -> String {
        let answer = raw(
            mock,
            &format!("GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", mock.hosts[0]),
        );
        assert!(answer.starts_with("HTTP/1.1 200"), "{path}: {answer}");
        answer.split_once("\r\n\r\n").unwrap().1.to_owned()
    }

    /// The status line and `Content-Range` of a ranged `GET path`, and the body's length.
    fn ranged_get(mock: &Mock, path: &str, range: &str) -> (String, Option<String>, usize) {
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\nRange: {range}\r\n\r\n",
            mock.hosts[0]
        );
        let port = mock.origin.rsplit(':').next().unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", port.parse().unwrap())).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let split = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(answer[..split].to_vec()).unwrap();
        let status = head.lines().next().unwrap().to_owned();
        let content_range = head
            .lines()
            .find_map(|line| line.strip_prefix("Content-Range: "))
            .map(str::to_owned);
        (status, content_range, answer.len() - split - 4)
    }

    #[test]
    fn apks_answer_ranges_and_each_is_logged_with_its_range() {
        let mock = start().unwrap();
        let split = format!("/apk/{SUBSTITUTE_SPLIT}");
        let total = mock.apk(SUBSTITUTE_SPLIT).unwrap().bytes.len();
        assert!(total > PADDING, "{total}");

        let (status, range, len) = ranged_get(&mock, &split, "bytes=0-0");
        assert_eq!(status, "HTTP/1.1 206 Partial Content");
        assert_eq!(range, Some(format!("bytes 0-0/{total}")));
        assert_eq!(len, 1);

        let (status, range, len) = ranged_get(&mock, &split, &format!("bytes={}-", total - 10));
        assert_eq!(status, "HTTP/1.1 206 Partial Content");
        assert_eq!(
            range,
            Some(format!("bytes {}-{}/{total}", total - 10, total - 1))
        );
        assert_eq!(len, 10);

        let (status, range, len) = ranged_get(&mock, &split, &format!("bytes={total}-"));
        assert_eq!(status, "HTTP/1.1 416 Range Not Satisfiable");
        assert_eq!(range, Some(format!("bytes */{total}")));
        assert_eq!(len, 0);

        let (status, _, len) = ranged_get(&mock, "/apk/base.apk", "bytes=x");
        assert_eq!(status, "HTTP/1.1 416 Range Not Satisfiable");
        assert_eq!(len, 0);

        assert!(body(&mock, "/__mock/launch-sources").starts_with('['));
        assert!(!body(&mock, "/__mock/launch-hashes").is_empty());
        let state = mock.state();
        assert_eq!(
            state.requests,
            [
                format!("GET {split} bytes=0-0"),
                format!("GET {split} bytes={}-", total - 10),
                format!("GET {split} bytes={total}-"),
                "GET /apk/base.apk bytes=x".to_owned(),
            ]
        );
        assert!(state.foreign.is_empty());
    }

    /// Sends a `GET path` from its own thread, so one the mock never answers fails a test instead of hanging it.
    fn get_later(mock: &Arc<Mock>, path: &str) -> std::sync::mpsc::Receiver<String> {
        let (send, answer) = std::sync::mpsc::channel();
        let (mock, path) = (Arc::clone(mock), path.to_owned());
        thread::spawn(move || send.send(body(&mock, &path)));
        answer
    }

    #[test]
    fn a_held_file_waits_for_its_release_and_holds_up_nothing_else() {
        use std::time::{Duration, Instant};

        const LONG: Duration = Duration::from_secs(10);
        let mock = start().unwrap();
        let post = |path: &str| {
            let request = format!(
                "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Length: 0\r\n\r\n",
                mock.hosts[0]
            );
            assert!(raw(&mock, &request).starts_with("HTTP/1.1 200"), "{path}");
        };
        let held = format!("/launch-files/{MOD_FILE}");
        let list = "/versiondb/versions.arm64-v8a.json.min";

        post(&format!("/__mock/hold{held}"));
        let answer = get_later(&mock, &held);
        let asked = Instant::now();
        while mock.state().requests.is_empty() {
            assert!(asked.elapsed() < LONG, "the held request never arrived");
            thread::sleep(Duration::from_millis(5));
        }
        assert!(get_later(&mock, list).recv_timeout(LONG).is_ok());
        assert!(answer.recv_timeout(Duration::from_millis(200)).is_err());

        post(&format!("/__mock/release{held}"));
        let fixture = "fixture compatibility mod";
        assert!(answer.recv_timeout(LONG).unwrap().starts_with(fixture));
        let again = get_later(&mock, &held).recv_timeout(LONG).unwrap();
        assert!(again.starts_with(fixture));
        // `post` fails unless the mock answers 200, also for a path that isn't held.
        post(&format!("/__mock/release{held}"));
        assert_eq!(
            mock.state().requests,
            [
                format!("GET {held}"),
                format!("GET {list}"),
                format!("GET {held}")
            ]
        );
    }

    #[test]
    fn launch_sources_are_refused_for_another_host() {
        let mock = start().unwrap();
        let request = "GET /__mock/launch-sources HTTP/1.1\r\nHost: example.com\r\n\r\n";
        assert!(raw(&mock, request).starts_with("HTTP/1.1 403"));
        assert_eq!(mock.state().foreign, ["GET example.com"]);
    }

    /// Set in the child process [`newest_download_brings_the_launch_files_from_the_mock`] starts: the parent's mock,
    /// and the data folder.
    #[cfg(debug_assertions)]
    const CHILD_ORIGIN: &str = "MOCK_GOOGLE_TEST_ORIGIN";
    #[cfg(debug_assertions)]
    const CHILD_DATA: &str = "MOCK_GOOGLE_TEST_DATA";

    /// What T-093's spec drives through the app: launch-sources and launch-hashes written to files the way the E2E
    /// setup will, then `install::make_ready` with them, with every other host sent to the mock as a proxy request.
    /// `std::env::set_var` is unsafe in edition 2024 and the workspace forbids unsafe code, so the download runs in a
    /// child process of this test binary with the variables set; this process holds the mock and reads its log.
    #[cfg(debug_assertions)]
    #[test]
    fn newest_download_brings_the_launch_files_from_the_mock() {
        use launcher_core::launch::LAUNCH_HASHES_ENV;
        use launcher_core::launch_files::SOURCES_ENV;

        if let Some(origin) = std::env::var_os(CHILD_ORIGIN) {
            let data = std::env::var_os(CHILD_DATA).unwrap();
            download_in_child(&origin.into_string().unwrap(), data.as_ref());
            return;
        }
        let mock = start().unwrap();
        let temp = TempDir::new("launch-files");
        let (sources, hashes) = (temp.0.join("sources.json"), temp.0.join("hashes.txt"));
        std::fs::write(&sources, body(&mock, "/__mock/launch-sources")).unwrap();
        std::fs::write(&hashes, body(&mock, "/__mock/launch-hashes")).unwrap();
        let port = mock.origin.rsplit(':').next().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::newest_download_brings_the_launch_files_from_the_mock",
                "--nocapture",
            ])
            .env(CHILD_ORIGIN, &mock.origin)
            .env(CHILD_DATA, temp.0.join("data"))
            .env(SOURCES_ENV, &sources)
            .env(LAUNCH_HASHES_ENV, &hashes)
            .env("ALL_PROXY", format!("http://127.0.0.1:{port}"))
            .env("NO_PROXY", "localhost")
            .output()
            .unwrap();
        let (stdout, stderr) = (
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        assert!(output.status.success(), "{stdout}\n{stderr}");
        assert!(
            stdout.contains("1 passed"),
            "the child ran no test: {stdout}"
        );

        let state = mock.state();
        let split = format!("GET /apk/{SUBSTITUTE_SPLIT}");
        let ranges: Vec<(u64, u64)> = state
            .requests
            .iter()
            .filter_map(|line| line.strip_prefix(&split))
            .map(|range| {
                let (first, last) = range
                    .strip_prefix(" bytes=")
                    .and_then(|span| span.split_once('-'))
                    .unwrap_or_else(|| {
                        panic!("the split was not read by a bounded range: {range:?}")
                    });
                (first.parse().unwrap(), last.parse().unwrap())
            })
            .collect();
        let read: u64 = ranges.iter().map(|(first, last)| last - first + 1).sum();
        eprintln!("split {SUBSTITUTE_SPLIT} read by ranges {ranges:?}, {read} bytes in all");
        assert!(!ranges.is_empty());
        assert!(read < 1024 * 1024, "{read} bytes of the split were read");
        for request in [
            "GET /apk/base.apk",
            "GET /apk/split.apk",
            "GET /launch-files/playfab.zip",
            "GET /launch-files/mvk-angle.zip",
            "GET /launch-files/libmcpelauncher-updates.so",
        ] {
            assert!(
                state.requests.iter().any(|line| line == request),
                "{request}: {:?}",
                state.requests
            );
        }
        assert!(
            !state
                .requests
                .iter()
                .any(|line| line.contains(SUBSTITUTE_BASE)),
            "the substitute's base was downloaded"
        );
        assert!(!state.requests.iter().any(|line| line.contains("__mock")));
        assert_eq!(state.foreign, Vec::<String>::new());
    }

    #[cfg(debug_assertions)]
    fn download_in_child(origin: &str, data: &std::path::Path) {
        use std::sync::atomic::AtomicBool;

        use launcher_core::endpoints::{Endpoints, Google};
        use launcher_core::google::auth::Client;
        use launcher_core::google::play::{self, TermsConsent};
        use launcher_core::http::Http;
        use launcher_core::install::{Event, InstallError, ReadyError};
        use launcher_core::keychain::{Backend, Secret};
        use launcher_core::launch::LAUNCH_HASHES_ENV;
        use launcher_core::launch_files::LaunchFiles;
        use launcher_core::{google, install, versiondb};

        let (http, store) = (Http::new(), Backend::Memory.open());
        let google = Google {
            base: origin.to_owned(),
        };
        let endpoints = Endpoints {
            versiondb: format!("{origin}/versiondb"),
        };
        let oauth = Secret::new("fake-oauth-token-for-e2e");
        google::sign_in(&Client::new(&http, &google), &*store, &oauth).unwrap();
        google::checkin::check_in(&http, &google, &*store).unwrap();
        play::setup(&http, &google, &*store).unwrap();
        play::accept_shown_terms(
            &http,
            &google,
            &*store,
            TERMS,
            TermsConsent::from_user_action,
        )
        .unwrap();
        let code = versiondb::code_of(&http, &endpoints, NEWEST.0).unwrap();

        let launch_files = LaunchFiles::for_version(NEWEST.0).unwrap();
        let mut files = Vec::new();
        let ready = install::make_ready(
            &http,
            &google,
            &*store,
            data,
            NEWEST.0,
            code,
            &launch_files,
            &mut |event| {
                if let Event::File { name, .. } = event {
                    files.push(name.to_owned());
                }
            },
            &AtomicBool::new(false),
        );
        let folder = ready.unwrap();
        assert!(folder.join(GAME_LIBRARY).is_file());
        assert_eq!(
            files,
            [
                "base.apk",
                "split_config.arm64_v8a.apk",
                "libmaesdk",
                "playfab",
                "graphics",
                "mod"
            ]
        );

        let hashes = std::fs::read_to_string(std::env::var_os(LAUNCH_HASHES_ENV).unwrap()).unwrap();
        let lines: Vec<(&str, &str)> = hashes
            .lines()
            .map(|line| line.split_once("  ").unwrap())
            .collect();
        assert_eq!(lines.len(), 7);
        for (hex, file) in lines {
            let bytes =
                std::fs::read(data.join(file)).unwrap_or_else(|error| panic!("{file}: {error}"));
            assert_eq!(super::hex(&Sha256::digest(&bytes)), hex, "{file}");
        }

        // Nothing is left to fetch, so a second download is refused as installed.
        let again = install::make_ready(
            &http,
            &google,
            &*store,
            data,
            NEWEST.0,
            code,
            &launch_files,
            &mut |_| {},
            &AtomicBool::new(false),
        );
        assert!(
            matches!(
                again,
                Err(ReadyError::Version(InstallError::AlreadyInstalled { .. }))
            ),
            "{again:?}"
        );
    }

    /// Deletes the folder when the test ends, whether it passes or panics.
    #[cfg(debug_assertions)]
    struct TempDir(std::path::PathBuf);

    #[cfg(debug_assertions)]
    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("bmac-mock-google-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    #[cfg(debug_assertions)]
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
