//! `versions_import_apks` with synthetic APKs from `apk::fixture` against a mock Google. The panel is a closure and the
//! store is in memory. The APKs carry the signature of the fixtures' trusted signer, but for the test about signatures.

use std::io;
use std::net::{TcpListener, TcpStream};

use launcher_core::apk::fixture::{Entry, KeyKind, SPLIT, Signer, trusted_signer, zip_entries};
use launcher_core::endpoints::Google;
use launcher_core::google::proto::play::{
    AndroidAppDeliveryData, DeliveryResponse, Payload, ResponseWrapper, SplitDeliveryData,
    TocResponse,
};
use launcher_core::keychain::{Backend, Key, Secret};
use mockito::{Matcher, ServerGuard};
use prost::Message;

use super::*;
use crate::ipc::{ApkImportFailure, Store, Tokens};
use crate::version_import::{ApkImport, versions_import_apks_from};
use crate::versions_installed_from;

const CODE: u32 = 972_607_101;
const PACK: &str = "install_pack";
/// Every picked file has this in its name.
const PICKED_APK: &str = "players-own-apk";

type ApkAnswer = Result<Option<Imported>, ApkImportFailure>;

/// A Google that has the account and the device, and asks for no terms.
struct Play {
    server: ServerGuard,
    store: Store,
}

fn wrapped(payload: Payload) -> Vec<u8> {
    ResponseWrapper {
        payload: Some(payload),
        ..ResponseWrapper::default()
    }
    .encode_to_vec()
}

fn offer(splits: &[&str]) -> Vec<u8> {
    let url = Some("https://play.example.test/fake-url".to_owned());
    let split = |id: &&str| SplitDeliveryData {
        id: Some((*id).to_owned()),
        download_size: Some(1),
        download_url: url.clone(),
        ..SplitDeliveryData::default()
    };
    wrapped(Payload {
        delivery_response: Some(DeliveryResponse {
            app_delivery_data: Some(AndroidAppDeliveryData {
                download_size: Some(1),
                download_url: url.clone(),
                split_delivery_data: splits.iter().map(split).collect(),
                ..AndroidAppDeliveryData::default()
            }),
            ..DeliveryResponse::default()
        }),
        ..Payload::default()
    })
}

fn memory_store() -> Store {
    let store = Tokens::new(Ok(Backend::Memory)).store().unwrap();
    for (key, value) in [
        (Key::AccountToken, "fake-account-token"),
        (Key::Email, "player@example.test"),
        (Key::AndroidId, "feedfacecafebeef"),
    ] {
        store.set(key, &Secret::new(value)).unwrap();
    }
    store
}

impl Play {
    /// Answers the delivery request for [`CODE`] with `status` and `body`.
    fn answering(status: usize, body: Vec<u8>) -> Self {
        Self::with_terms(TocResponse::default(), status, body)
    }

    fn offering(splits: &[&str]) -> Self {
        Self::answering(200, offer(splits))
    }

    fn with_terms(terms: TocResponse, status: usize, body: Vec<u8>) -> Self {
        let mut server = mockito::Server::new();
        server
            .mock("POST", "/auth")
            .with_body("Auth=fake-auth\n")
            .create();
        server.mock("GET", "/fdfe/userSettings").create();
        server
            .mock("GET", "/fdfe/toc")
            .with_body(wrapped(Payload {
                toc_response: Some(terms),
                ..Payload::default()
            }))
            .create();
        let delivery = format!("^/fdfe/delivery\\?.*vc={CODE}&");
        server
            .mock("GET", Matcher::Regex(delivery))
            .with_status(status)
            .with_body(body)
            .create();
        Self {
            server,
            store: memory_store(),
        }
    }

    /// Fails when it is asserted after any request to Google.
    fn silent() -> (Self, [mockito::Mock; 2]) {
        let mut server = mockito::Server::new();
        let none =
            ["GET", "POST"].map(|method| server.mock(method, Matcher::Any).expect(0).create());
        let store = memory_store();
        (Self { server, store }, none)
    }

    fn google(&self) -> Google {
        Google {
            base: self.server.url(),
        }
    }
}

/// A signed APK.
fn apk(split: Option<&str>, package: &str, code: u32, entries: &[Entry<'_>]) -> Vec<u8> {
    trusted_signer().sign(&unsigned_apk(split, package, code, entries))
}

fn unsigned_apk(split: Option<&str>, package: &str, code: u32, entries: &[Entry<'_>]) -> Vec<u8> {
    let manifest = match split {
        Some(split) => Manifest::split(Encoding::Utf8, split),
        None => {
            Manifest::base(Encoding::Utf8).with("versionName", true, Value::Str(VERSION.to_owned()))
        }
    };
    let manifest = manifest
        .with("package", false, Value::Str(package.to_owned()))
        .with("versionCode", true, Value::Int(code))
        .to_axml();
    let mut all = vec![Entry::File(MANIFEST_ENTRY, &manifest)];
    all.extend_from_slice(entries);
    zip_entries(&all)
}

fn base() -> Vec<u8> {
    let asset = format!("assets/{SECRET_ITEM}");
    apk(None, GAME_PACKAGES[0], CODE, &[Entry::File(&asset, b"{}")])
}

fn split(id: &str, code: u32) -> Vec<u8> {
    let library = [Entry::File(GAME_LIBRARY, b"not a real library")];
    let entries = if id == SPLIT { &library[..] } else { &[] };
    apk(Some(id), GAME_PACKAGES[0], code, entries)
}

fn source(s: &Scratch, google: Google, store: &Store) -> ApkImport {
    ApkImport {
        google,
        store: Store::clone(store),
        data_dir: s.data(),
    }
}

impl Scratch {
    /// Writes the files a player picks, in a folder of their own.
    fn picked(&self, apks: &[Vec<u8>]) -> Vec<PathBuf> {
        let write_one = |(n, bytes): (usize, &Vec<u8>)| {
            let path = self.0.join(PICKED).join(format!("{PICKED_APK}-{n}.apk"));
            write(&path, bytes);
            path
        };
        apks.iter().enumerate().map(write_one).collect()
    }

    fn whole_set(&self) -> Vec<PathBuf> {
        self.picked(&[base(), split(SPLIT, CODE)])
    }

    /// What the UI gets, checked to leave the place free and to hold nothing of the player's or Google's.
    fn import_apks(&self, play: &Play, apks: Vec<PathBuf>) -> Json {
        self.answer_apks(play, move || Ok(Some(apks)))
    }

    fn answer_apks(
        &self,
        play: &Play,
        pick: impl FnOnce() -> Result<Option<Vec<PathBuf>>, ErrorKind> + Send + 'static,
    ) -> Json {
        let downloads = Downloads::default();
        let source = source(self, play.google(), &play.store);
        let answer =
            tauri::async_runtime::block_on(versions_import_apks_from(source, &downloads, pick));
        assert!(
            downloads.start_import().is_ok(),
            "{answer:?} kept the place"
        );
        let answer = shown(answer);
        let text = answer.to_string();
        for leak in [
            "/",
            PICKED,
            PICKED_APK,
            SECRET_ITEM,
            "http",
            "fake-",
            "feedface",
            "example.test",
        ] {
            assert!(!text.contains(leak), "{leak:?} reached the UI: {text}");
        }
        answer
    }
}

fn shown(answer: ApkAnswer) -> Json {
    match answer {
        Ok(imported) => json!(imported),
        Err(failure) => json!({ "error": failure }),
    }
}

fn failed(kind: &str) -> Json {
    json!({ "error": { "kind": kind, "file": null } })
}

fn missing(file: &str) -> Json {
    json!({ "error": { "kind": "missing_apk", "file": file } })
}

#[test]
fn apks_google_play_offers_are_installed_and_the_answer_is_the_versions_name_only() {
    let s = Scratch::new("apks-import");
    let play = Play::offering(&[SPLIT, PACK, "config.en"]);
    let apks = s.picked(&[split(PACK, CODE), split(SPLIT, CODE), base()]);
    assert_eq!(s.import_apks(&play, apks), json!({ "name": VERSION }));
    assert_eq!(s.installed(), [VERSION]);
}

#[test]
fn a_cancel_is_null_and_a_panel_that_fails_or_panics_frees_the_place() {
    let s = Scratch::new("apks-cancel");
    let (play, none) = Play::silent();
    assert_eq!(s.answer_apks(&play, || Ok(None)), Json::Null);
    let broken = s.answer_apks(&play, || Err(ErrorKind::Internal));
    assert_eq!(broken, failed("internal"));
    let panicked = s.answer_apks(&play, || panic!("the panel broke"));
    assert_eq!(panicked, failed("internal"));
    assert!(!s.data().exists());
    for mock in none {
        mock.assert();
    }
}

/// The rule of ADR-002, question 2, as the app keeps it.
#[test]
fn without_google_plays_offer_nothing_is_installed_and_the_kind_says_what_to_do() {
    let signed_out = || {
        let play = Play::offering(&[SPLIT]);
        play.store.delete(Key::AccountToken).unwrap();
        play
    };
    let terms = || {
        let terms = TocResponse {
            tos_content: Some("Fake terms".to_owned()),
            tos_token: Some("fake-tos-token".to_owned()),
            ..TocResponse::default()
        };
        Play::with_terms(terms, 200, offer(&[SPLIT]))
    };
    let not_offered = || {
        let refusal = DeliveryResponse {
            status: Some(3),
            app_delivery_data: None,
        };
        let body = wrapped(Payload {
            delivery_response: Some(refusal),
            ..Payload::default()
        });
        Play::answering(200, body)
    };
    let cases: [(Play, &str); 6] = [
        (signed_out(), "not_signed_in"),
        (Play::answering(401, offer(&[SPLIT])), "not_signed_in"),
        (terms(), "terms_not_accepted"),
        (not_offered(), "not_offered"),
        (Play::answering(503, offer(&[SPLIT])), "unusable"),
        // A split name that is no plain one, which must not reach the UI as a file to add.
        (Play::offering(&[SPLIT, "../fake-split"]), "unusable"),
    ];
    let s = Scratch::new("apks-refused");
    for (mut play, kind) in cases {
        let accept = play
            .server
            .mock("POST", "/fdfe/acceptTos")
            .expect(0)
            .create();
        assert_eq!(s.import_apks(&play, s.whole_set()), failed(kind));
        assert!(!s.data().exists(), "{kind}");
        accept.assert();
    }
}

#[test]
fn a_missing_apk_is_named_by_what_google_play_calls_it() {
    let s = Scratch::new("apks-missing");
    let play = Play::offering(&[SPLIT, PACK, "config.en"]);
    let import = |apks: &[Vec<u8>]| s.import_apks(&play, s.picked(apks));
    assert_eq!(
        import(&[base(), split(SPLIT, CODE)]),
        missing("split_install_pack.apk")
    );
    assert_eq!(
        import(&[base(), split(PACK, CODE)]),
        missing("split_config.arm64_v8a.apk")
    );
    assert_eq!(
        import(&[split(SPLIT, CODE), split(PACK, CODE)]),
        missing("base.apk")
    );
    assert!(s.installed().is_empty());
}

#[test]
fn files_that_are_no_set_no_apk_or_another_app_have_a_kind_each() {
    let s = Scratch::new("apks-unusable");
    let play = Play::offering(&[SPLIT]);
    let cases: [(&str, Vec<Vec<u8>>); 6] = [
        ("mixed_apks", vec![base(), split(SPLIT, CODE - 1)]),
        ("mixed_apks", vec![base(), base()]),
        ("bad_apk", vec![base(), b"not an APK".to_vec()]),
        ("bad_apk", vec![base()[..100].to_vec()]),
        ("bad_apk", vec![apk(None, GAME_PACKAGES[0], 0, &[])]),
        ("other_app", vec![apk(None, PACKAGE, CODE, &[])]),
    ];
    for (kind, apks) in cases {
        assert_eq!(s.import_apks(&play, s.picked(&apks)), failed(kind));
    }
    assert_eq!(s.import_apks(&play, vec![s.0.join("gone")]), failed("disk"));
    assert!(s.installed().is_empty());
}

#[test]
fn an_apk_minecraft_did_not_sign_is_not_genuine_and_google_is_not_asked() {
    let s = Scratch::new("apks-not-genuine");
    let (play, none) = Play::silent();
    let library = [Entry::File(GAME_LIBRARY, b"not a real library")];
    let unsigned = unsigned_apk(Some(SPLIT), GAME_PACKAGES[0], CODE, &library);
    let other_signer = Signer::new(KeyKind::P256).sign(&unsigned);
    let mut changed = trusted_signer().sign(&unsigned);
    // The first entry's time.
    changed[10] ^= 1;
    for split in [unsigned, other_signer, changed] {
        let answer = s.import_apks(&play, s.picked(&[base(), split]));
        assert_eq!(answer, failed("not_genuine"));
    }
    assert!(!s.data().exists());
    for mock in none {
        mock.assert();
    }
}

#[test]
fn what_stands_in_the_way_in_bmacs_own_folder_has_the_kinds_of_a_folder_import() {
    let s = Scratch::new("apks-own-folder");
    let play = Play::offering(&[SPLIT]);
    let inside = s.versions().join(format!("{PICKED_APK}.apk"));
    write(&inside, &base());
    assert_eq!(s.import_apks(&play, vec![inside]), failed("own_folder"));

    set_mode(&s.versions(), 0o555);
    let import = || s.import_apks(&play, s.whole_set());
    assert_eq!(import(), failed("folder_unwritable"));
    set_mode(&s.versions(), 0o755);
    assert_eq!(import(), json!({ "name": VERSION }));

    let (silent, none) = Play::silent();
    let again = s.import_apks(&silent, s.whole_set());
    assert_eq!(again, failed("already_installed"));
    for mock in none {
        mock.assert();
    }
}

/// An APK import after its first poll, on a thread of its own as [`ask`] does.
fn ask_apks(
    source: ApkImport,
    downloads: &'static Downloads,
    pick: impl FnOnce() -> Result<Option<Vec<PathBuf>>, ErrorKind> + Send + 'static,
) -> (impl Future<Output = ApkAnswer>, Poll<ApkAnswer>) {
    let (polled, first) = mpsc::channel();
    thread::spawn(move || {
        let mut importing = Box::pin(versions_import_apks_from(source, downloads, pick));
        let answer = importing
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()));
        let _ = polled.send((importing, answer));
    });
    first
        .recv_timeout(LONG)
        .expect("asking for an APK import blocked its thread")
}

/// Checks that no version work starts, and that what does not need the place does not wait for it.
fn assert_only_version_work_waits(s: &Scratch, store: &Store, downloads: &'static Downloads) {
    assert_busy(s, downloads);
    let nowhere = Google {
        base: "http://127.0.0.1:1".to_owned(),
    };
    let (_, second) = ask_apks(source(s, nowhere, store), downloads, || {
        panic!("a second panel opened")
    });
    let busy = Err(ApkImportFailure::from(ErrorKind::Busy));
    assert_eq!(second, Poll::Ready(busy));
    assert!(store.get(Key::Email).unwrap().is_some());
    let installed = tauri::async_runtime::block_on(versions_installed_from(s.data()));
    assert_eq!(installed.map(|list| list.len()), Ok(0));
}

/// The connection an import opens to `listener`. Fails when none comes, as from an import that asks Google nothing.
fn accept_in_time(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + LONG;
    loop {
        match listener.accept() {
            Ok((connection, _)) => return connection,
            Err(error) => assert_eq!(error.kind(), io::ErrorKind::WouldBlock),
        }
        assert!(Instant::now() < deadline, "the import never asked Google");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn while_the_panel_is_open_and_google_does_not_answer_only_version_work_is_busy() {
    let s = Scratch::new("apks-running");
    let downloads = downloads();
    let store = memory_store();
    // Takes a connection, as its backlog does, and never answers.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let google = Google {
        base: format!("http://{}", listener.local_addr().unwrap()),
    };
    let (answer, panel) = mpsc::channel();
    let (importing, first) = ask_apks(source(&s, google, &store), downloads, move || {
        panel.recv().unwrap()
    });
    assert_eq!(first, Poll::Pending);
    assert_only_version_work_waits(&s, &store, downloads);

    let started = Instant::now();
    answer.send(Ok(Some(s.whole_set()))).unwrap();
    let asking = accept_in_time(&listener);
    assert_only_version_work_waits(&s, &store, downloads);
    assert!(
        started.elapsed() < LONG,
        "something waited for Google's answer"
    );
    drop((asking, listener));

    let answer = tauri::async_runtime::block_on(importing);
    assert_eq!(shown(answer), failed("network"));
    assert!(downloads.start_import().is_ok());
    assert!(!s.data().exists());
}

#[test]
fn an_apk_import_is_busy_and_opens_no_panel_while_other_version_work_holds_the_place() {
    let s = Scratch::new("apks-busy");
    let downloads = downloads();
    let play = Play::offering(&[SPLIT]);
    let import = |pick| {
        let source = source(&s, play.google(), &play.store);
        shown(tauri::async_runtime::block_on(versions_import_apks_from(
            source, downloads, pick,
        )))
    };
    let place = downloads.start_delete().unwrap();
    let no_panel: fn() -> _ = || panic!("a panel opened");
    assert_eq!(import(no_panel), failed("busy"));
    drop(place);
    assert_eq!(import(|| Ok(None)), Json::Null);
}
