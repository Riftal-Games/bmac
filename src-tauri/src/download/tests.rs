use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, mpsc};

use launcher_core::apk::MANIFEST_ENTRY;
use launcher_core::apk::extract::GAME_LIBRARY;
use launcher_core::apk::fixture::{Encoding, Entry, Manifest, Value, zip_entries};
use launcher_core::download::DownloadError;
use launcher_core::endpoints::{Endpoints, Google};
use launcher_core::google::proto::play::{
    AndroidAppDeliveryData, DeliveryResponse, HttpCookie, Payload, ResponseWrapper,
    SplitDeliveryData, TocResponse,
};
use launcher_core::install::InstallError;
use launcher_core::keychain::{Backend, Key, Secret};
use launcher_core::launch::{HashedFile, Role, SubstituteFile};
use launcher_core::launch_files::{Archive, LaunchFiles};
use mockito::{Matcher, Mock, ServerGuard};
use prost::Message;
use serde_json::json;

use launcher_core::install::Event;

use super::{DownloadEvent, Downloads, Job, forward, run};
use crate::ipc::{ErrorKind, Tokens};
use crate::version_import::versions_import_from;
use crate::versions_delete_from;

const NAME: &str = "1.21.72.01";
/// A version no download here is for.
const OTHER: &str = "1.21.70.03";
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

const SUBSTITUTE_VERSION: &str = "1.26.0.2";
const SUBSTITUTE_CODE: u64 = 972_600_002;
const PLAYFAB: &str = "mods/patches/libPlayFabMultiplayer.so";
const MOD: &str = "mods/libmcpelauncher-updates.so";
const LIBMAESDK: &str = "substitutes/1.26.0.2/libmaesdk.so";

/// A launch file's bytes as it ends up under `launch-files/`, and their sha256. Not a real library.
struct Fixture {
    file: &'static str,
    bytes: Vec<u8>,
    sha256: &'static str,
}

/// libmaesdk.so, read out of 1.26.0.2's native split, then PlayFab and the mod as plain files, in the order a
/// download fetches them. The hashes are `shasum -a 256` of these exact bytes.
fn fixtures() -> [Fixture; 3] {
    [
        Fixture {
            file: LIBMAESDK,
            bytes: vec![b'l'; 50_000],
            sha256: "5965032b9ec1e1fac35301ed9a89f560c4b8024f175bf4780707984a2feb02b0",
        },
        Fixture {
            file: PLAYFAB,
            bytes: vec![b'p'; 30_000],
            sha256: "c63a62f3d7fd7c57c64139dceca32203de8966c3df6cd75b5513fa74bb96228c",
        },
        Fixture {
            file: MOD,
            bytes: vec![b'm'; 20_000],
            sha256: "ee32dbb3a9f2cfb978d5adfa356add04179725f4f1935b24788e3533003cd126",
        },
    ]
}

/// The source ids a download names them by, with their sizes, in [`fixtures`] order.
const SOURCES: [(&str, usize); 3] = [("libmaesdk", 50_000), ("playfab", 30_000), ("mod", 20_000)];

/// The `progress` events of launch files fetched whole.
fn fetched(sources: &[(&str, usize)]) -> Vec<serde_json::Value> {
    sources
        .iter()
        .flat_map(|&(file, size)| {
            [
                json!({ "event": "progress", "file": file, "done": 0, "total": size }),
                json!({ "event": "progress", "file": file, "done": size, "total": size }),
            ]
        })
        .collect()
}

fn delivery_path(code: u64) -> Matcher {
    Matcher::Regex(format!("^/fdfe/delivery\\?.*vc={code}&"))
}

/// The `bytes=start-last` range a request asks for.
fn asked(request: &mockito::Request) -> (usize, usize) {
    let value = request.header("range")[0].to_str().unwrap().to_owned();
    let (start, last) = value
        .strip_prefix("bytes=")
        .and_then(|span| span.split_once('-'))
        .unwrap();
    (start.parse().unwrap(), last.parse().unwrap())
}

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
    launch_files: LaunchFiles,
}

impl Drop for Fake {
    fn drop(&mut self) {
        // The data folder holds no link: the download refuses to write through one.
        let _ = fs::remove_dir_all(&self.data);
    }
}

impl Fake {
    fn new(test: &str, terms: bool) -> Self {
        let data =
            std::env::temp_dir().join(format!("bmac-app-download-{}-{test}", std::process::id()));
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
            launch_files: LaunchFiles::for_version(NAME).unwrap(),
        }
    }

    /// Gives [`NAME`] the launch files of [`fixtures`], served by this fake: PlayFab and the mod under `/public/`,
    /// libmaesdk.so out of 1.26.0.2's split under `/apk/`.
    fn with_launch_files(mut self) -> Self {
        let [libmaesdk, playfab, module] = fixtures();
        let url = self.server.url();
        let plain = |fixture: &Fixture, name: &str| Archive {
            name: name.to_owned(),
            url: format!("{url}/public/{name}"),
            size: fixture.bytes.len() as u64,
            sha256: fixture.sha256.to_owned(),
            folder: None,
            entries: Vec::new(),
            file: Some(fixture.file.to_owned()),
        };
        let hashed = |fixture: &Fixture, role| HashedFile {
            role,
            file: fixture.file,
            sha256: fixture.sha256.to_owned(),
            size: Some(fixture.bytes.len() as u64),
        };
        let substitute = SubstituteFile {
            role: Role::Libmaesdk {
                from: SUBSTITUTE_VERSION,
            },
            version: SUBSTITUTE_VERSION,
            version_code: SUBSTITUTE_CODE,
            library: "libmaesdk.so",
            sha256: libmaesdk.sha256.to_owned(),
            size: Some(libmaesdk.bytes.len() as u64),
        };
        self.launch_files = LaunchFiles::from_parts(
            vec![plain(&playfab, "playfab.so"), plain(&module, "mod.so")],
            &[
                hashed(&playfab, Role::PlayFab),
                hashed(&module, Role::CompatibilityMod),
            ],
            vec![substitute],
        )
        .unwrap();
        self
    }

    /// Serves the public launch file `name`, `playfab.so` or `mod.so`, expecting `requests` requests without a
    /// cookie.
    fn serve_public(&mut self, name: &str, requests: usize) -> Mock {
        let [_, playfab, module] = fixtures();
        let bytes = if name == "playfab.so" {
            playfab
        } else {
            module
        };
        self.server
            .mock("GET", format!("/public/{name}").as_str())
            .match_header("cookie", Matcher::Missing)
            .with_body(bytes.bytes)
            .expect(requests)
            .create()
    }

    /// 1.26.0.2's delivery, asked once, and its native split by ranges with the download cookie. Its base is never
    /// downloaded.
    fn serve_substitute(&mut self) -> Vec<Mock> {
        let [libmaesdk, ..] = fixtures();
        let split = Arc::new(zip_entries(&[
            Entry::File("lib/arm64-v8a/libother.so", &[7u8; 10_000]),
            Entry::File("lib/arm64-v8a/libmaesdk.so", &libmaesdk.bytes),
        ]));
        let url = self.server.url();
        let data = AndroidAppDeliveryData {
            download_size: Some(1_000),
            download_url: Some(format!("{url}/apk/other-base")),
            download_auth_cookie: vec![HttpCookie {
                name: Some("Fake".to_owned()),
                value: Some(COOKIE.to_owned()),
            }],
            split_delivery_data: vec![SplitDeliveryData {
                id: Some("config.arm64_v8a".to_owned()),
                download_size: Some(split.len() as i64),
                download_url: Some(format!("{url}/apk/other-split")),
                ..SplitDeliveryData::default()
            }],
            ..AndroidAppDeliveryData::default()
        };
        let plan = self
            .server
            .mock("GET", delivery_path(SUBSTITUTE_CODE))
            .with_body(wrapper(Payload {
                delivery_response: Some(DeliveryResponse {
                    status: None,
                    app_delivery_data: Some(data),
                }),
                ..Payload::default()
            }))
            .expect(1)
            .create();
        let base = self
            .server
            .mock("GET", "/apk/other-base")
            .expect(0)
            .create();
        let body = Arc::clone(&split);
        let ranges = self
            .server
            .mock("GET", "/apk/other-split")
            .match_header("range", Matcher::Regex(r"^bytes=\d+-\d+$".into()))
            .match_header("cookie", format!("Fake={COOKIE}").as_str())
            .with_status(206)
            .with_header_from_request("content-range", move |request| {
                let (start, last) = asked(request);
                format!("bytes {start}-{last}/{}", split.len())
            })
            .with_body_from_request(move |request| {
                let (start, last) = asked(request);
                body[start..=last].to_vec()
            })
            .expect_at_least(1)
            .create();
        vec![plan, base, ranges]
    }

    /// A complete version folder of [`NAME`], as an earlier download left it.
    fn put_version(&self) {
        self.put_version_named(NAME);
    }

    fn put_version_named(&self, name: &str) {
        let folder = self.data.join("versions").join(name);
        let library = folder.join(GAME_LIBRARY);
        fs::create_dir_all(library.parent().unwrap()).unwrap();
        fs::write(&library, b"not a real library").unwrap();
        fs::write(folder.join(MANIFEST_ENTRY), b"").unwrap();
    }

    fn version(&self) -> PathBuf {
        self.data.join("versions").join(NAME)
    }

    fn launch_file(&self, file: &str) -> PathBuf {
        self.data.join("launch-files").join(file)
    }

    fn put_launch_file(&self, fixture: &Fixture) {
        let path = self.launch_file(fixture.file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, &fixture.bytes).unwrap();
    }

    fn assert_launch_files(&self) {
        for fixture in fixtures() {
            let placed = fs::read(self.launch_file(fixture.file)).unwrap();
            assert!(placed == fixture.bytes, "{}", fixture.file);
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
            .mock("GET", delivery_path(u64::from(CODE)))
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
            launch_files: Ok(self.launch_files.clone()),
        }
    }

    /// Runs one download of `name` and returns its events, each checked to carry no secret.
    fn run(&self, downloads: &Downloads, name: &str, cancel: bool) -> Vec<serde_json::Value> {
        self.run_cancelling(downloads, name, cancel, None)
    }

    /// [`Fake::run`], cancelling through `downloads`, as `versions_download_cancel` does, once the file
    /// `cancel_at` starts.
    fn run_cancelling(
        &self,
        downloads: &Downloads,
        name: &str,
        cancel: bool,
        cancel_at: Option<&'static str>,
    ) -> Vec<serde_json::Value> {
        let slot = downloads.start(name).unwrap();
        slot.cancel.store(cancel, Ordering::SeqCst);
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let canceller = Arc::new(Downloads(Arc::clone(&downloads.0)));
        let running = name.to_owned();
        tauri::async_runtime::block_on(run(self.job(), name.to_owned(), slot, move |event| {
            if let DownloadEvent::Progress { file, done: 0, .. } = &event
                && Some(file.as_str()) == cancel_at
            {
                assert!(canceller.cancel(&running));
            }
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
        for folder in self.data_folder_names() {
            assert!(!text.contains(&folder), "{folder:?} leaked in {text}");
        }
        without_intermediate_progress(values)
    }

    /// The data folder as the download is given it and as the file system resolves it, then the run folder's own
    /// name, which no event has a reason to hold either.
    fn data_folder_names(&self) -> Vec<String> {
        let mut names = vec![self.data.to_string_lossy().into_owned()];
        if let Ok(resolved) = fs::canonicalize(&self.data) {
            names.push(resolved.to_string_lossy().into_owned());
        }
        if let Some(run) = self.data.parent().and_then(|run| run.file_name()) {
            names.push(run.to_string_lossy().into_owned());
        }
        names
    }
}

/// `events` without the `progress` events between a file's first (`done` 0) and last (`done == total`), which a
/// transfer slow enough to outlast `install::PROGRESS_INTERVAL` adds. Each one dropped must name the file whose
/// first event came last, and count up from that file's event before it.
fn without_intermediate_progress(events: Vec<serde_json::Value>) -> Vec<serde_json::Value> {
    let mut current: Option<(String, u64)> = None;
    let mut kept = Vec::with_capacity(events.len());
    for event in events {
        if event["event"] == "progress" {
            let file = event["file"].as_str().unwrap().to_owned();
            let done = event["done"].as_u64().unwrap();
            let total = event["total"].as_u64().unwrap();
            if done == 0 {
                current = Some((file, 0));
            } else {
                let (started, last) = current
                    .as_ref()
                    .unwrap_or_else(|| panic!("{event} before its file's first event"));
                assert_eq!(*started, file, "{event} is not the file in progress");
                assert!(done > *last, "{event} does not count up from {last}");
                current = Some((file, done));
                if done < total {
                    continue;
                }
            }
        }
        kept.push(event);
    }
    kept
}

/// A folder shared with other tests could be removed by one while another creates its own in it.
#[test]
fn a_data_folder_is_directly_in_the_temp_folder_and_removed_at_the_end() {
    let fake = Fake::new("own_folder", false);
    let data = fake.data.clone();
    assert!(data.is_dir());
    assert_eq!(data.parent(), Some(&*std::env::temp_dir()));
    drop(fake);
    assert!(!data.exists());
}

#[test]
fn intermediate_progress_is_dropped_only_for_the_file_in_progress_counting_up() {
    let progress = |file: &str, done: u64| json!({ "event": "progress", "file": file, "done": done, "total": 10 });
    let events = vec![
        json!({ "event": "started" }),
        progress("playfab", 0),
        progress("playfab", 4),
        progress("playfab", 7),
        progress("playfab", 10),
        progress("mod", 0),
        progress("mod", 10),
    ];
    assert_eq!(
        without_intermediate_progress(events),
        [
            json!({ "event": "started" }),
            progress("playfab", 0),
            progress("playfab", 10),
            progress("mod", 0),
            progress("mod", 10),
        ]
    );
    for wrong in [
        vec![progress("playfab", 0), progress("mod", 4)],
        vec![
            progress("playfab", 0),
            progress("playfab", 7),
            progress("playfab", 4),
        ],
        vec![progress("playfab", 4)],
    ] {
        let text = format!("{wrong:?}");
        let result = std::panic::catch_unwind(|| without_intermediate_progress(wrong));
        assert!(result.is_err(), "accepted {text}");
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
        DownloadEvent::Finished { apks_left: 2 },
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
            { "event": "finished", "apks_left": 2 },
            { "event": "failed", "kind": "terms_not_accepted" },
            { "event": "cancelled" },
        ])
    );
    let finished = serde_json::to_value(DownloadEvent::Finished { apks_left: 0 }).unwrap();
    assert!(finished.get("path").is_none(), "{finished}");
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
fn a_download_is_busy_during_a_delete_and_a_cancel_does_not_touch_the_delete() {
    let downloads = Downloads::default();
    let place = downloads.start_delete().unwrap();
    assert_eq!(downloads.start(NAME).err(), Some(ErrorKind::Busy));
    assert_eq!(downloads.start_delete().err(), Some(ErrorKind::Busy));
    assert!(!downloads.cancel(NAME));
    assert_eq!(downloads.start(NAME).err(), Some(ErrorKind::Busy));
    drop(place);
    assert!(downloads.start(NAME).is_ok());
}

#[test]
fn a_download_and_an_import_are_busy_during_each_other_and_free_the_place() {
    let downloads = Arc::new(Downloads::default());
    let no_data = PathBuf::from("/nowhere");
    let slot = downloads.start(NAME).unwrap();
    let refused = versions_import_from(no_data.clone(), &downloads, || {
        panic!("a panel opened during a download")
    });
    assert_eq!(
        tauri::async_runtime::block_on(refused),
        Err(ErrorKind::Busy)
    );
    drop(slot);

    let (opened, is_open) = mpsc::channel();
    let (cancel, cancelled) = mpsc::channel();
    let shared = Arc::clone(&downloads);
    let importing = std::thread::spawn(move || {
        tauri::async_runtime::block_on(versions_import_from(no_data, &shared, move || {
            opened.send(()).unwrap();
            cancelled.recv().unwrap()
        }))
    });
    // The import got the place the download freed.
    is_open.recv().unwrap();
    assert_eq!(downloads.start(NAME).err(), Some(ErrorKind::Busy));
    assert!(!downloads.cancel(NAME));
    assert_eq!(downloads.start(NAME).err(), Some(ErrorKind::Busy));
    cancel.send(Ok(None)).unwrap();
    assert_eq!(importing.join().unwrap(), Ok(None));
    assert!(downloads.start(NAME).is_ok());
}

#[test]
fn a_delete_that_panics_frees_the_place() {
    let downloads = Downloads::default();
    let place = downloads.start_delete().unwrap();
    let panicked = std::thread::spawn(move || {
        let _place = place;
        panic!("a delete that panics");
    })
    .join();
    assert!(panicked.is_err());
    assert!(downloads.start(NAME).is_ok());
}

/// The UI may offer Delete again as soon as it sees the last event, so the place is free by then.
#[test]
fn a_delete_of_any_version_is_busy_from_a_downloads_first_event_until_its_last() {
    let mut fake = Fake::new("delete_busy", false);
    let _offer = fake.offer();
    fake.put_version_named(OTHER);
    let downloads = Downloads::default();
    let slot = downloads.start(NAME).unwrap();
    let shared = Arc::new(Downloads(Arc::clone(&downloads.0)));
    let data = fake.data.clone();
    let answers = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&answers);
    tauri::async_runtime::block_on(async move {
        let job = fake.job();
        run(job, NAME.to_owned(), slot, move |event| {
            let deleting = versions_delete_from(data.clone(), &shared, OTHER.to_owned());
            // Events come from inside the runtime too, which may not block on a future itself.
            let answer = std::thread::scope(|scope| {
                scope
                    .spawn(|| tauri::async_runtime::block_on(deleting))
                    .join()
                    .unwrap()
            });
            sink.lock().unwrap().push((event, answer));
        })
        .await;
        assert!(fake.version().join(GAME_LIBRARY).is_file());
        assert!(!fake.data.join("versions").join(OTHER).exists());
    });
    let answers = answers.lock().unwrap();
    let ((last, deleted), during) = answers.split_last().unwrap();
    assert_eq!(*last, DownloadEvent::Finished { apks_left: 0 });
    assert_eq!(*deleted, Ok(()));
    assert!(during.len() >= 5, "{during:?}");
    for (event, answer) in during {
        assert_eq!(*answer, Err(ErrorKind::Busy), "at {event:?}");
    }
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
            json!({ "event": "finished", "apks_left": 0 }),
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

#[test]
fn a_recipe_versions_download_plans_its_launch_files_and_names_their_progress_by_source_id() {
    let mut fake = Fake::new("launch_files", false).with_launch_files();
    let (plan, file) = fake.offer();
    let substitute = fake.serve_substitute();
    let public = [
        fake.serve_public("playfab.so", 1),
        fake.serve_public("mod.so", 1),
    ];
    let size = game_apk().len();
    let launch_total: usize = SOURCES.iter().map(|(_, size)| size).sum();

    let events = fake.run(&Downloads::default(), NAME, false);

    let mut expected = vec![
        json!({ "event": "started" }),
        json!({ "event": "planned", "files": 4, "total": size + launch_total }),
        json!({ "event": "progress", "file": "base.apk", "done": 0, "total": size }),
        json!({ "event": "progress", "file": "base.apk", "done": size, "total": size }),
        json!({ "event": "extracting" }),
    ];
    expected.extend(fetched(&SOURCES));
    expected.push(json!({ "event": "finished", "apks_left": 0 }));
    assert_eq!(events, expected);
    assert!(fake.version().join(GAME_LIBRARY).is_file());
    fake.assert_launch_files();
    for mock in substitute.iter().chain(&public).chain([&plan, &file]) {
        mock.assert();
    }
    fake.accept.assert();
}

#[test]
fn no_event_of_a_full_download_holds_the_data_folders_path() {
    let mut fake = Fake::new("no_path", false).with_launch_files();
    let _offer = fake.offer();
    let _substitute = fake.serve_substitute();
    let _public = [
        fake.serve_public("playfab.so", 1),
        fake.serve_public("mod.so", 1),
    ];

    let events = fake.run(&Downloads::default(), NAME, false);

    assert_eq!(
        events.last(),
        Some(&json!({ "event": "finished", "apks_left": 0 }))
    );
    assert!(fake.version().join(GAME_LIBRARY).is_file());
    fake.assert_launch_files();
    let folders = fake.data_folder_names();
    assert!(folders[0].starts_with(std::env::temp_dir().to_str().unwrap()));
    for event in &events {
        let text = serde_json::to_string(event).unwrap();
        for folder in &folders {
            assert!(!text.contains(folder.as_str()), "{folder:?} in {text}");
        }
    }
}

#[test]
fn an_installed_recipe_version_with_a_launch_file_missing_finishes_with_only_that_file() {
    let mut fake = Fake::new("launch_file_missing", false).with_launch_files();
    let google = fake
        .server
        .mock("GET", Matcher::Regex("^/(fdfe/delivery|apk/)".into()))
        .expect(0)
        .create();
    let playfab = fake.serve_public("playfab.so", 0);
    let module = fake.serve_public("mod.so", 1);
    fake.put_version();
    let [libmaesdk, placed, _] = fixtures();
    fake.put_launch_file(&libmaesdk);
    fake.put_launch_file(&placed);

    let events = fake.run(&Downloads::default(), NAME, false);

    let mut expected = vec![
        json!({ "event": "started" }),
        json!({ "event": "planned", "files": 1, "total": SOURCES[2].1 }),
    ];
    expected.extend(fetched(&SOURCES[2..]));
    expected.push(json!({ "event": "finished", "apks_left": 0 }));
    assert_eq!(events, expected);
    fake.assert_launch_files();
    google.assert();
    playfab.assert();
    module.assert();
}

#[test]
fn a_cancel_during_the_launch_files_keeps_the_version_and_the_next_download_fetches_only_the_rest()
{
    let mut fake = Fake::new("launch_files_cancel", false).with_launch_files();
    let (plan, file) = fake.offer();
    let substitute = fake.serve_substitute();
    let [_, playfab, _] = fixtures();
    let cancelled = fake
        .server
        .mock("GET", "/public/playfab.so")
        .with_body(&playfab.bytes)
        .expect_at_most(1)
        .create();
    let later = fake.serve_public("mod.so", 0);
    let downloads = Downloads::default();

    let first = fake.run_cancelling(&downloads, NAME, false, Some("playfab"));

    assert_eq!(
        first[first.len() - 2..],
        [
            json!({ "event": "progress", "file": "playfab", "done": 0, "total": SOURCES[1].1 }),
            json!({ "event": "cancelled" }),
        ]
    );
    assert!(fake.version().join(GAME_LIBRARY).is_file());
    assert!(fake.launch_file(LIBMAESDK).is_file());
    assert!(!fake.launch_file(PLAYFAB).exists());
    cancelled.assert();
    later.assert();
    cancelled.remove();
    later.remove();
    let rest = [
        fake.serve_public("playfab.so", 1),
        fake.serve_public("mod.so", 1),
    ];

    let second = fake.run(&downloads, NAME, false);

    let launch_total: usize = SOURCES[1..].iter().map(|(_, size)| size).sum();
    let mut expected = vec![
        json!({ "event": "started" }),
        json!({ "event": "planned", "files": 2, "total": launch_total }),
    ];
    expected.extend(fetched(&SOURCES[1..]));
    expected.push(json!({ "event": "finished", "apks_left": 0 }));
    assert_eq!(second, expected);
    fake.assert_launch_files();
    for mock in substitute.iter().chain(&rest).chain([&plan, &file]) {
        mock.assert();
    }
}

#[test]
fn a_launch_file_that_fails_its_check_fails_as_check_failed_and_keeps_the_version() {
    let mut fake = Fake::new("launch_file_check", false).with_launch_files();
    let [libmaesdk, playfab, module] = fixtures();
    let wrong = fake
        .server
        .mock("GET", "/public/mod.so")
        .with_body(vec![b'x'; module.bytes.len()])
        .expect(1)
        .create();
    fake.put_version();
    fake.put_launch_file(&libmaesdk);
    fake.put_launch_file(&playfab);

    let events = fake.run(&Downloads::default(), NAME, false);

    assert_eq!(
        events.last(),
        Some(&json!({ "event": "failed", "kind": "check_failed" }))
    );
    assert!(fake.version().join(GAME_LIBRARY).is_file());
    assert!(!fake.launch_file(MOD).exists());
    wrong.assert();
}

#[test]
fn while_google_asks_for_terms_an_installed_versions_launch_files_fail_as_its_download_does() {
    let mut fake = Fake::new("launch_files_terms", true).with_launch_files();
    let untouched = fake
        .server
        .mock(
            "GET",
            Matcher::Regex("^/(fdfe/delivery|apk/|public/)".into()),
        )
        .expect(0)
        .create();
    fake.put_version();

    let events = fake.run(&Downloads::default(), NAME, false);

    assert_eq!(
        events,
        [
            json!({ "event": "started" }),
            json!({ "event": "failed", "kind": "terms_not_accepted" }),
        ]
    );
    assert!(!fake.data.join("launch-files").exists());
    fake.accept.assert();
    untouched.assert();
}
