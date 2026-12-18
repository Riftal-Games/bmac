use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::apk::fixture::{Encoding, Entry, Manifest, Value, zip_entries};
use launcher_core::download::DownloadError;
use launcher_core::endpoints::{Endpoints, Google};
use launcher_core::google::proto::play::{
    AndroidAppDeliveryData, DeliveryResponse, HttpCookie, Payload, ResponseWrapper, TocResponse,
};
use launcher_core::install::InstallError;
use launcher_core::keychain::{Backend, Key, Secret};
use mockito::{Matcher, Mock, ServerGuard};
use prost::Message;
use serde_json::json;

use launcher_core::install::Event;

use super::{DownloadEvent, Downloads, Job, forward, run};
use crate::ipc::{ErrorKind, Tokens};

const NAME: &str = "1.21.72.01";
const CODE: u32 = 972107201;
const LIST: &str = r#"[[972107201,"1.21.72.01",0]]"#;
const COOKIE: &str = "fake-download-cookie-for-tests";
const SECRETS: [&str; 7] = [
    COOKIE,
    "fake-market-auth",
    "fake-account-token",
    "fake-tos-token",
    "feedface",
    "example.test",
    "fake-consistency",
];

fn wrapper(payload: Payload) -> Vec<u8> {
    ResponseWrapper {
        payload: Some(payload),
        ..ResponseWrapper::default()
    }
    .encode_to_vec()
}

/// A base APK of version [`NAME`] that holds the game library, so it installs with no split.
fn game_apk() -> Vec<u8> {
    let manifest = Manifest::base(Encoding::Utf16)
        .with(
            "package",
            false,
            Value::Str("com.mojang.minecraftpe".to_owned()),
        )
        .with("versionCode", true, Value::Int(CODE))
        .with("versionName", true, Value::Str(NAME.to_owned()))
        .to_axml();
    zip_entries(&[
        Entry::File("AndroidManifest.xml", &manifest),
        Entry::File(GAME_LIBRARY, b"not a real library"),
    ])
}

/// One mock server for the version list, Google and the APK; a signed-in, checked-in memory store; and an empty
/// data folder under the temp folder, deleted when the value is dropped. `accept` counts `acceptTos` requests and
/// expects none.
struct Fake {
    server: ServerGuard,
    accept: Mock,
    tokens: Tokens,
    data: PathBuf,
}

impl Drop for Fake {
    fn drop(&mut self) {
        // The data folder holds no link: the download refuses to write through one.
        let _ = fs::remove_dir_all(&self.data);
        // Gone once the last test of this run has dropped its folder.
        if let Some(run) = self.data.parent() {
            let _ = fs::remove_dir(run);
        }
    }
}

impl Fake {
    fn new(test: &str, terms: bool) -> Self {
        let data = std::env::temp_dir()
            .join(format!("bmac-app-download-{}", std::process::id()))
            .join(test);
        if fs::symlink_metadata(&data).is_ok() {
            fs::remove_dir_all(&data).unwrap();
        }
        fs::create_dir_all(&data).unwrap();
        let mut server = mockito::Server::new();
        server
            .mock("GET", "/versions.arm64-v8a.json.min")
            .with_body(LIST)
            .create();
        server
            .mock("POST", "/auth")
            .with_body("Auth=fake-market-auth-for-tests\n")
            .create();
        server.mock("GET", "/fdfe/userSettings").create();
        let toc = if terms {
            TocResponse {
                tos_content: Some("<p>Fake terms</p>".to_owned()),
                tos_token: Some("fake-tos-token-for-tests".to_owned()),
                ..TocResponse::default()
            }
        } else {
            TocResponse::default()
        };
        server
            .mock("GET", "/fdfe/toc")
            .with_body(wrapper(Payload {
                toc_response: Some(toc),
                ..Payload::default()
            }))
            .create();
        let accept = server
            .mock("POST", Matcher::Regex("acceptTos".into()))
            .expect(0)
            .create();
        let tokens = Tokens::new(Ok(Backend::Memory));
        let store = tokens.store().unwrap();
        for (key, value) in [
            (Key::AccountToken, "fake-account-token-for-tests"),
            (Key::Email, "player@example.test"),
            (Key::AndroidId, "feedfacecafebeef"),
            (Key::CheckinConsistencyToken, "fake-consistency-for-tests"),
        ] {
            store.set(key, &Secret::new(value)).unwrap();
        }
        Self {
            server,
            accept,
            tokens,
            data,
        }
    }

    /// Offers [`game_apk`] for download, with the download cookie.
    fn offer(&mut self) -> (Mock, Mock) {
        let apk = game_apk();
        let data = AndroidAppDeliveryData {
            download_size: Some(apk.len() as i64),
            download_url: Some(format!("{}/apk/base", self.server.url())),
            download_auth_cookie: vec![HttpCookie {
                name: Some("Fake".to_owned()),
                value: Some(COOKIE.to_owned()),
            }],
            ..AndroidAppDeliveryData::default()
        };
        let plan = self
            .server
            .mock("GET", Matcher::Regex("^/fdfe/delivery".into()))
            .with_body(wrapper(Payload {
                delivery_response: Some(DeliveryResponse {
                    status: None,
                    app_delivery_data: Some(data),
                }),
                ..Payload::default()
            }))
            .create();
        let file = self
            .server
            .mock("GET", "/apk/base")
            .match_header("cookie", format!("Fake={COOKIE}").as_str())
            .with_body(apk)
            .create();
        (plan, file)
    }

    fn job(&self) -> Job {
        Job {
            endpoints: Endpoints {
                versiondb: self.server.url(),
            },
            google: Google {
                base: self.server.url(),
            },
            data_dir: Ok(self.data.clone()),
            store: self.tokens.store(),
        }
    }

    /// Runs one download of `name` and returns its events, each checked to carry no secret.
    fn run(&self, downloads: &Downloads, name: &str, cancel: bool) -> Vec<serde_json::Value> {
        let slot = downloads.start(name).unwrap();
        slot.cancel.store(cancel, Ordering::SeqCst);
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        tauri::async_runtime::block_on(run(self.job(), name.to_owned(), slot, move |event| {
            sink.lock().unwrap().push(event)
        }));
        let events = events.lock().unwrap().clone();
        let values: Vec<_> = events
            .iter()
            .map(|event| serde_json::to_value(event).unwrap())
            .collect();
        let text = serde_json::to_string(&values).unwrap();
        for secret in SECRETS
            .iter()
            .chain(&["http", "127.0.0.1", "cookie", "token"])
        {
            assert!(!text.contains(secret), "{secret:?} leaked in {text}");
        }
        values
    }
}

#[test]
fn every_download_event_serialises_to_its_event_tag_and_fields() {
    let events = [
        DownloadEvent::Started,
        DownloadEvent::Planned {
            files: 2,
            total: 770_100_000,
        },
        DownloadEvent::Progress {
            file: "base.apk".to_owned(),
            done: 5,
            total: 10,
        },
        DownloadEvent::Extracting,
        DownloadEvent::Finished {
            path: "/data/versions/1.21.72.01".to_owned(),
            apks_left: 2,
        },
        DownloadEvent::Failed {
            kind: ErrorKind::TermsNotAccepted,
        },
        DownloadEvent::Cancelled,
    ];
    assert_eq!(
        serde_json::to_value(events).unwrap(),
        json!([
            { "event": "started" },
            { "event": "planned", "files": 2, "total": 770_100_000 },
            { "event": "progress", "file": "base.apk", "done": 5, "total": 10 },
            { "event": "extracting" },
            { "event": "finished", "path": "/data/versions/1.21.72.01", "apks_left": 2 },
            { "event": "failed", "kind": "terms_not_accepted" },
            { "event": "cancelled" },
        ])
    );
}

#[test]
fn a_second_download_is_busy_until_the_first_ends_and_cancel_names_the_running_one() {
    let downloads = Downloads::default();
    let slot = downloads.start(NAME).unwrap();
    assert_eq!(downloads.start("1.21.70.03").err(), Some(ErrorKind::Busy));
    assert_eq!(downloads.start(NAME).err(), Some(ErrorKind::Busy));
    assert!(!downloads.cancel("1.21.70.03"));
    assert!(!slot.cancel.load(Ordering::SeqCst));
    assert!(downloads.cancel(NAME));
    assert!(slot.cancel.load(Ordering::SeqCst));
    drop(slot);
    assert!(!downloads.cancel(NAME));
    assert!(downloads.start("1.21.70.03").is_ok());
}

#[test]
fn a_full_download_reports_progress_then_finished_and_frees_the_place() {
    let mut fake = Fake::new("full", false);
    let (plan, file) = fake.offer();
    let downloads = Downloads::default();
    let size = game_apk().len();

    let events = fake.run(&downloads, NAME, false);

    let path = fake.data.join("versions").join(NAME);
    assert_eq!(
        events,
        [
            json!({ "event": "started" }),
            json!({ "event": "planned", "files": 1, "total": size }),
            json!({ "event": "progress", "file": "base.apk", "done": 0, "total": size }),
            json!({ "event": "progress", "file": "base.apk", "done": size, "total": size }),
            json!({ "event": "extracting" }),
            json!({ "event": "finished", "path": path.to_str().unwrap(), "apks_left": 0 }),
        ]
    );
    assert!(path.join(GAME_LIBRARY).is_file());
    plan.assert();
    file.assert();
    fake.accept.assert();
    assert!(downloads.start(NAME).is_ok());
}

#[test]
fn while_google_asks_for_terms_the_download_fails_and_accepts_nothing() {
    let mut fake = Fake::new("terms", true);
    let (plan, _) = fake.offer();
    let events = fake.run(&Downloads::default(), NAME, false);
    assert_eq!(
        events,
        [
            json!({ "event": "started" }),
            json!({ "event": "failed", "kind": "terms_not_accepted" }),
        ]
    );
    fake.accept.assert();
    assert!(!plan.matched());
}

#[test]
fn a_name_missing_from_the_version_list_fails_before_google_is_asked() {
    let mut fake = Fake::new("unknown", false);
    let (plan, _) = fake.offer();
    let events = fake.run(&Downloads::default(), "1.0.0.1", false);
    assert_eq!(
        events,
        [
            json!({ "event": "started" }),
            json!({ "event": "failed", "kind": "unknown_version" }),
        ]
    );
    assert!(!plan.matched());
}

#[test]
fn a_cancelled_download_ends_with_cancelled_and_installs_nothing() {
    let mut fake = Fake::new("cancelled", false);
    let (_, file) = fake.offer();
    let events = fake.run(&Downloads::default(), NAME, true);
    assert_eq!(
        events,
        [
            json!({ "event": "started" }),
            json!({ "event": "cancelled" })
        ]
    );
    assert!(!file.matched());
    assert!(!fake.data.join("versions").join(NAME).exists());
}

#[test]
fn a_cancel_inside_launcher_core_is_the_cancelled_kind() {
    let error = InstallError::Download {
        file: "base.apk".to_owned(),
        error: DownloadError::Cancelled,
    };
    assert_eq!(ErrorKind::from(error), ErrorKind::Cancelled);
}

#[test]
fn apks_left_on_disk_are_counted_for_finished_and_not_sent_as_events() {
    let sent = Mutex::new(Vec::new());
    let emit = |event| sent.lock().unwrap().push(event);
    let mut apks_left = 0;
    let folder = PathBuf::from("/data/downloads/1.21.72.01");
    for event in [
        Event::Extracting,
        Event::NotDeleted {
            files: 2,
            folder: &folder,
        },
        Event::NotDeleted {
            files: 1,
            folder: &folder,
        },
    ] {
        forward(&event, &mut apks_left, &emit);
    }
    assert_eq!(apks_left, 3);
    assert_eq!(*sent.lock().unwrap(), [DownloadEvent::Extracting]);
}

#[test]
fn a_test_data_folder_is_deleted_when_its_fake_is_dropped() {
    let fake = Fake::new("dropped", false);
    let data = fake.data.clone();
    fs::create_dir_all(data.join("versions").join(NAME)).unwrap();
    drop(fake);
    assert!(!data.exists());
}
