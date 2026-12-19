//! `install::download_version` against one mockito server that plays Google (auth, toc, delivery) and serves
//! synthetic APKs from `apk::fixture`, with the in-memory token store and a data folder under Cargo's per-target
//! temporary directory. No real game file and no real token is used.
//!
//! Debug builds only: plain http to the mock server is allowed only there.
#![cfg(debug_assertions)]

mod install {
    use std::fs;
    use std::io;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use launcher_core::apk::extract::{ExtractError, GAME_LIBRARY};
    use launcher_core::apk::fixture::{Encoding, Entry, Manifest, Value, zip_entries};
    use launcher_core::download::DownloadError;
    use launcher_core::endpoints::Google;
    use launcher_core::http::Http;
    use launcher_core::install::{self, Event, InstallError};
    use launcher_core::keychain::{Backend, Key, Secret, TokenStore};
    use mockito::{Matcher, Mock, ServerGuard};
    use sha2::{Digest as _, Sha256};

    const NAME: &str = "1.21.72.01";
    const CODE: u32 = 972107201;
    const COOKIE: &str = "fake-download-cookie-for-tests";
    const SPLIT_FILE: &str = "split_config.arm64_v8a.apk";
    const ASSET: &[u8] = b"a fake asset";
    const LIBRARY: &[u8] = b"not a real library";

    fn varint(mut value: u64, out: &mut Vec<u8>) {
        while value >= 0x80 {
            out.push((value as u8 & 0x7f) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    fn field(tag: u64, value: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        varint(tag << 3 | 2, &mut out);
        varint(value.len() as u64, &mut out);
        out.extend_from_slice(value);
        out
    }

    fn int(tag: u64, value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        varint(tag << 3, &mut out);
        varint(value, &mut out);
        out
    }

    fn game_manifest(split: Option<&str>) -> Manifest {
        let manifest = match split {
            None => Manifest::base(Encoding::Utf16).with(
                "versionName",
                true,
                Value::Str(NAME.to_owned()),
            ),
            Some(split) => Manifest::split(Encoding::Utf8, split),
        };
        manifest
            .with(
                "package",
                false,
                Value::Str("com.mojang.minecraftpe".to_owned()),
            )
            .with("versionCode", true, Value::Int(CODE))
    }

    /// The base APK with one asset, and the arm64 split with the game library.
    fn game_apks() -> [Vec<u8>; 2] {
        let base = game_manifest(None).to_axml();
        let split = game_manifest(Some("config.arm64_v8a")).to_axml();
        [
            zip_entries(&[
                Entry::File("AndroidManifest.xml", &base),
                Entry::File("assets/fake.txt", ASSET),
            ]),
            zip_entries(&[
                Entry::File("AndroidManifest.xml", &split),
                Entry::File(GAME_LIBRARY, LIBRARY),
            ]),
        ]
    }

    /// One file of a delivery answer: its URL path, its size as Play states it, and its SHA-256 if any.
    struct Offered<'a> {
        path: &'a str,
        size: usize,
        sha256: Option<[u8; 32]>,
    }

    fn sha256(bytes: &[u8]) -> [u8; 32] {
        Sha256::digest(bytes).into()
    }

    /// `deliveryResponse` [21] with downloadSize [1], downloadUrl [3], downloadAuthCookie [5], splits [15] and
    /// sha256 [19]; a split has id [1], downloadSize [2], downloadUrl [5] and sha256 [9].
    fn delivery(base_url: &str, base: &Offered, split: &Offered) -> Vec<u8> {
        let hash = |tag, file: &Offered| {
            file.sha256
                .map(|digest| field(tag, STANDARD.encode(digest).as_bytes()))
                .unwrap_or_default()
        };
        let url = |file: &Offered| format!("{base_url}{}", file.path);
        let split = [
            field(1, b"config.arm64_v8a"),
            int(2, split.size as u64),
            field(5, url(split).as_bytes()),
            hash(9, split),
        ]
        .concat();
        let data = [
            int(1, base.size as u64),
            field(3, url(base).as_bytes()),
            field(
                5,
                &[field(1, b"Fake"), field(2, COOKIE.as_bytes())].concat(),
            ),
            field(15, &split),
            hash(19, base),
        ]
        .concat();
        field(1, &field(21, &field(2, &data)))
    }

    fn delivery_path(code: u64) -> String {
        format!("/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc={code}&fdcf=1&fdcf=2")
    }

    /// A split of the same size as the real one whose library has another name, so it has no game library.
    fn split_without_library() -> Vec<u8> {
        let split = game_manifest(Some("config.arm64_v8a")).to_axml();
        zip_entries(&[
            Entry::File("AndroidManifest.xml", &split),
            Entry::File("lib/arm64-v8a/libminecraftpf.so", LIBRARY),
        ])
    }

    struct Scratch {
        server: ServerGuard,
        data: PathBuf,
        store: Box<dyn TokenStore>,
        apks: [Vec<u8>; 2],
    }

    impl Scratch {
        fn new(test: &str, toc: &[u8]) -> Self {
            let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join("install")
                .join(test);
            let outside = data.with_extension("outside");
            for old in [&data, &outside] {
                // A link is removed, not followed.
                if fs::symlink_metadata(old).is_ok() {
                    fs::remove_dir_all(old).unwrap();
                }
            }
            let mut server = mockito::Server::new();
            server
                .mock("POST", "/auth")
                .with_body("Auth=fake-auth\n")
                .create();
            server.mock("GET", "/fdfe/userSettings").create();
            server
                .mock("GET", "/fdfe/toc")
                .with_body(field(1, &field(6, toc)))
                .create();
            let store = Backend::Memory.open();
            for (key, value) in [
                (Key::AccountToken, "fake-account-token"),
                (Key::Email, "player@example.test"),
                (Key::AndroidId, "feedfacecafebeef"),
                (Key::CheckinConsistencyToken, "fake-consistency"),
            ] {
                store.set(key, &Secret::new(value)).unwrap();
            }
            Self {
                server,
                data,
                store,
                apks: game_apks(),
            }
        }

        fn offered(&self, index: usize) -> Offered<'static> {
            Offered {
                path: ["/apk/base", "/apk/split"][index],
                size: self.apks[index].len(),
                sha256: Some(sha256(&self.apks[index])),
            }
        }

        fn plan(&mut self, base: &Offered, split: &Offered) -> Mock {
            self.plan_for(u64::from(CODE), base, split)
        }

        fn plan_for(&mut self, code: u64, base: &Offered, split: &Offered) -> Mock {
            let body = delivery(&self.server.url(), base, split);
            self.server
                .mock("GET", delivery_path(code).as_str())
                .with_body(body)
                .create()
        }

        /// Serves an APK in full to a request without `Range`, with the download cookie.
        fn serve(&mut self, index: usize) -> Mock {
            let path = self.offered(index).path;
            self.server
                .mock("GET", path)
                .match_header("cookie", format!("Fake={COOKIE}").as_str())
                .match_header("range", Matcher::Missing)
                .with_body(&self.apks[index])
                .create()
        }

        fn run(&self) -> (Result<PathBuf, InstallError>, Vec<String>) {
            self.run_as(NAME)
        }

        fn run_as(&self, name: &str) -> (Result<PathBuf, InstallError>, Vec<String>) {
            let mut events = Vec::new();
            let google = Google {
                base: self.server.url(),
            };
            let result = install::download_version(
                &Http::new(),
                &google,
                &*self.store,
                &self.data,
                name,
                u64::from(CODE),
                &mut |event| events.push(describe(&event)),
                &AtomicBool::new(false),
            );
            (result, events)
        }

        /// [`install::download_version_with`] for version `code`, with `free` bytes of free disk space.
        fn run_with(&self, code: u64, free: u64) -> Result<PathBuf, InstallError> {
            let google = Google {
                base: self.server.url(),
            };
            install::download_version_with(
                &Http::new(),
                &google,
                &*self.store,
                &self.data,
                NAME,
                code,
                &mut |_| {},
                &AtomicBool::new(false),
                &|_| Ok::<_, io::Error>(free),
            )
        }

        fn version(&self) -> PathBuf {
            self.data.join("versions").join(NAME)
        }

        fn downloads(&self) -> PathBuf {
            self.data.join("downloads").join(NAME)
        }
    }

    fn describe(event: &Event<'_>) -> String {
        match event {
            Event::Planned { files, total } => format!("planned {files} files {total} bytes"),
            Event::File {
                name, no_digest, ..
            } => format!("file {name} hash={}", no_digest.is_none()),
            Event::Progress { name, done, size } => format!("progress {name} {done}/{size}"),
            Event::Extracting => "extracting".to_owned(),
            Event::NotDeleted { files, .. } => format!("not deleted {files}"),
        }
    }

    fn no_terms() -> Vec<u8> {
        Vec::new()
    }

    /// Every file under `root` whose name ends in `.apk`.
    fn apks_under(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let Ok(entries) = fs::read_dir(root) else {
            return found;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                found.extend(apks_under(&path));
            } else if path.extension().is_some_and(|ext| ext == "apk") {
                found.push(path);
            }
        }
        found
    }

    /// The pid of a process that has exited.
    fn dead_pid() -> u32 {
        let mut child = std::process::Command::new("/usr/bin/true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        pid
    }

    #[test]
    fn a_full_run_extracts_the_version_and_deletes_the_apks() {
        let mut scratch = Scratch::new("full", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        scratch.plan(&base, &split);
        let base_mock = scratch.serve(0).expect(1);
        let split_mock = scratch.serve(1).expect(1);
        let versions = scratch.data.join("versions");
        let stale = versions.join(format!(".extract-1.2.3-{}-0", dead_pid()));
        let running = versions.join(format!(".extract-1.2.3-{}-0", std::process::id()));
        for folder in [&stale, &running] {
            fs::create_dir_all(folder.join("lib")).unwrap();
        }

        let (result, events) = scratch.run();

        assert_eq!(result.unwrap(), scratch.version());
        let read = |path: &str| fs::read(scratch.version().join(path)).unwrap();
        assert_eq!(read("assets/fake.txt"), ASSET);
        assert_eq!(read(GAME_LIBRARY), LIBRARY);
        assert_eq!(read("AndroidManifest.xml"), game_manifest(None).to_axml());
        assert!(!scratch.downloads().exists());
        assert_eq!(apks_under(&scratch.data), Vec::<PathBuf>::new());
        assert!(!stale.exists(), "a dead process's temp folder stays");
        assert!(running.exists(), "a running process's temp folder is gone");
        let (base_size, split_size) = (base.size, split.size);
        assert_eq!(
            events,
            [
                format!("planned 2 files {} bytes", base_size + split_size),
                "file base.apk hash=true".to_owned(),
                format!("progress base.apk {base_size}/{base_size}"),
                format!("file {SPLIT_FILE} hash=true"),
                format!("progress {SPLIT_FILE} {split_size}/{split_size}"),
                "extracting".to_owned(),
            ]
        );
        base_mock.assert();
        split_mock.assert();
    }

    #[test]
    fn a_rerun_after_an_interrupted_download_resumes_the_part_files() {
        let mut scratch = Scratch::new("resume", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        scratch.plan(&base, &split);
        let base_mock = scratch.serve(0).expect(1);
        let unavailable = scratch
            .server
            .mock("GET", split.path)
            .with_status(503)
            .create();

        let (first, _) = scratch.run();
        assert!(
            matches!(first, Err(InstallError::Download { ref file, .. }) if file == SPLIT_FILE),
            "{first:?}"
        );
        assert!(!scratch.version().exists());
        assert_eq!(apks_under(&scratch.data), Vec::<PathBuf>::new());
        unavailable.remove();

        // As if the split's download had been killed halfway.
        let half = split.size / 2;
        fs::write(
            scratch.downloads().join(format!("{SPLIT_FILE}.part")),
            &scratch.apks[1][..half],
        )
        .unwrap();
        let rest = scratch
            .server
            .mock("GET", split.path)
            .match_header("range", format!("bytes={half}-").as_str())
            .with_status(206)
            .with_header(
                "content-range",
                &format!("bytes {half}-{}/{}", split.size - 1, split.size),
            )
            .with_body(&scratch.apks[1][half..])
            .expect(1)
            .create();
        let whole_split = scratch.serve(1).expect(0);

        let (second, _) = scratch.run();

        assert_eq!(second.unwrap(), scratch.version());
        assert_eq!(
            fs::read(scratch.version().join(GAME_LIBRARY)).unwrap(),
            LIBRARY
        );
        assert_eq!(apks_under(&scratch.data), Vec::<PathBuf>::new());
        base_mock.assert();
        rest.assert();
        whole_split.assert();
    }

    #[test]
    fn a_size_or_hash_failure_leaves_no_version_folder_and_no_apks() {
        for (test, wrong_size) in [("hash", false), ("size", true)] {
            let mut scratch = Scratch::new(test, &no_terms());
            let base = scratch.offered(0);
            let mut split = scratch.offered(1);
            if wrong_size {
                split.size += 1;
            } else {
                split.sha256 = Some(sha256(b"another file"));
            }
            scratch.plan(&base, &split);
            scratch.serve(0);
            scratch.serve(1);

            let (result, events) = scratch.run();

            let error = result.unwrap_err();
            let expected = if wrong_size {
                DownloadError::SizeMismatch {
                    expected: split.size as u64,
                    actual: split.size as u64 - 1,
                }
            } else {
                DownloadError::HashMismatch
            };
            assert!(
                matches!(&error, InstallError::Download { file, error } if file == SPLIT_FILE && *error == expected),
                "{error:?}"
            );
            let text = format!("{error} {error:?} {events:?}");
            assert!(!text.contains("http") && !text.contains(COOKIE), "{text}");
            assert!(!scratch.version().exists());
            assert_eq!(apks_under(&scratch.data), Vec::<PathBuf>::new());
            assert!(
                !scratch
                    .downloads()
                    .join(format!("{SPLIT_FILE}.part"))
                    .exists()
            );
        }
    }

    #[test]
    fn an_installed_version_is_refused_before_google_is_asked() {
        let mut scratch = Scratch::new("installed", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        let delivery = scratch.plan(&base, &split).expect(0);
        let kept = scratch.version().join("kept.txt");
        let library = scratch.version().join(GAME_LIBRARY);
        fs::create_dir_all(library.parent().unwrap()).unwrap();
        fs::write(&library, "").unwrap();
        fs::write(scratch.version().join("AndroidManifest.xml"), "").unwrap();
        fs::write(&kept, "kept").unwrap();

        let (result, _) = scratch.run();

        assert_eq!(
            result.unwrap_err().to_string(),
            "game version 1.21.72.01 is already installed"
        );
        assert_eq!(fs::read_to_string(&kept).unwrap(), "kept");
        delivery.assert();
    }

    #[test]
    fn an_incomplete_version_folder_is_replaced_and_the_download_finishes() {
        let mut scratch = Scratch::new("incomplete", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        let delivery = scratch.plan(&base, &split).expect(1);
        let base_mock = scratch.serve(0).expect(1);
        let split_mock = scratch.serve(1).expect(1);
        let kept = scratch.version().join("kept.txt");
        fs::create_dir_all(scratch.version()).unwrap();
        fs::write(&kept, "partial").unwrap();

        let (result, events) = scratch.run();

        assert_eq!(result.unwrap(), scratch.version());
        assert!(!kept.exists());
        assert_eq!(
            fs::read(scratch.version().join(GAME_LIBRARY)).unwrap(),
            LIBRARY
        );
        let versions: Vec<String> = fs::read_dir(scratch.data.join("versions"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(versions, [NAME]);
        assert_eq!(events.last().map(String::as_str), Some("extracting"));
        delivery.assert();
        base_mock.assert();
        split_mock.assert();
    }

    #[test]
    fn a_base_apk_of_another_version_is_not_extracted() {
        let mut scratch = Scratch::new("wrong_version", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        scratch.plan(&base, &split);
        scratch.serve(0);
        scratch.serve(1);

        let (result, _) = scratch.run_as("1.21.72.02");

        assert!(
            matches!(result, Err(InstallError::WrongVersion)),
            "{result:?}"
        );
        assert!(!scratch.data.join("versions").exists());
        assert!(
            !scratch.data.join("downloads/1.21.72.02").exists(),
            "the APKs stay for a rerun"
        );
    }

    #[test]
    fn a_base_apk_with_another_version_code_is_not_extracted() {
        let mut scratch = Scratch::new("wrong_code", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        let code = u64::from(CODE) + 1;
        scratch.plan_for(code, &base, &split).expect(1);
        scratch.serve(0);
        scratch.serve(1);

        let result = scratch.run_with(code, u64::MAX);

        assert!(
            matches!(result, Err(InstallError::WrongVersion)),
            "{result:?}"
        );
        assert!(!scratch.data.join("versions").exists());
        assert!(!scratch.downloads().exists());
    }

    #[test]
    fn a_name_that_is_not_a_plain_folder_name_is_refused_before_google_is_asked() {
        let mut scratch = Scratch::new("bad_name", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        let delivery = scratch.plan(&base, &split).expect(0);

        for name in ["../1.21.72.01", "", "."] {
            let (result, _) = scratch.run_as(name);
            assert!(matches!(result, Err(InstallError::BadName)), "{result:?}");
        }
        assert!(!scratch.data.exists());
        delivery.assert();
    }

    #[test]
    fn each_linked_folder_is_refused_before_google_is_asked() {
        for (test, link, folder) in [
            ("link_data", "", "data"),
            ("link_versions", "versions", "versions"),
            ("link_downloads", "downloads", "downloads"),
            ("link_download", "downloads/1.21.72.01", "download"),
        ] {
            let mut scratch = Scratch::new(test, &no_terms());
            let (base, split) = (scratch.offered(0), scratch.offered(1));
            let delivery = scratch.plan(&base, &split).expect(0);
            let outside = scratch.data.with_extension("outside");
            fs::create_dir_all(&outside).unwrap();
            let link = scratch.data.join(link).components().collect::<PathBuf>();
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(&outside, &link).unwrap();

            let (result, _) = scratch.run();

            assert!(
                matches!(result, Err(InstallError::LinkedFolder { folder: found }) if found == folder),
                "{test}: {result:?}"
            );
            assert_eq!(fs::read_dir(&outside).unwrap().count(), 0, "{test}");
            delivery.assert();
        }
    }

    #[test]
    fn a_rerun_after_an_extraction_failure_fetches_the_apks_again() {
        let mut scratch = Scratch::new("extract_failure", &no_terms());
        let bad = split_without_library();
        assert_eq!(bad.len(), scratch.apks[1].len());
        let base = scratch.offered(0);
        let mut split = scratch.offered(1);
        split.sha256 = None;
        scratch.plan(&base, &split);
        let base_mock = scratch.serve(0).expect(2);
        let bad_split = scratch
            .server
            .mock("GET", split.path)
            .with_body(&bad)
            .expect(1)
            .create();

        let (first, _) = scratch.run();

        assert!(
            matches!(
                first,
                Err(InstallError::Extract(ExtractError::NoGameLibrary))
            ),
            "{first:?}"
        );
        assert!(!scratch.version().exists());
        assert!(!scratch.downloads().exists());
        bad_split.assert();
        bad_split.remove();
        let good_split = scratch.serve(1).expect(1);

        let (second, _) = scratch.run();

        assert_eq!(second.unwrap(), scratch.version());
        base_mock.assert();
        good_split.assert();
    }

    #[test]
    fn verified_apks_left_by_a_killed_extraction_are_checked_not_fetched_again() {
        let mut scratch = Scratch::new("left_apks", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        scratch.plan(&base, &split);
        let base_mock = scratch.serve(0).expect(0);
        let split_mock = scratch.serve(1).expect(1);
        fs::create_dir_all(scratch.downloads()).unwrap();
        fs::write(scratch.downloads().join("base.apk"), &scratch.apks[0]).unwrap();

        let (result, _) = scratch.run();

        assert_eq!(result.unwrap(), scratch.version());
        assert!(!scratch.downloads().exists());
        base_mock.assert();
        split_mock.assert();
    }

    #[test]
    fn the_free_disk_space_caps_what_the_extraction_may_write() {
        let mut scratch = Scratch::new("free_space", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        scratch.plan(&base, &split);
        scratch.serve(0);
        scratch.serve(1);

        let result = scratch.run_with(u64::from(CODE), 10);

        assert!(
            matches!(
                result,
                Err(InstallError::Extract(ExtractError::TooLarge { limit: 10 }))
            ),
            "{result:?}"
        );
        assert!(!scratch.version().exists());
    }

    #[test]
    fn a_resumed_download_plans_the_whole_size_and_reports_bytes_on_disk() {
        let mut scratch = Scratch::new("planned_resume", &no_terms());
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        scratch.plan(&base, &split);
        scratch.serve(0);
        fs::create_dir_all(scratch.downloads()).unwrap();
        let half = split.size / 2;
        fs::write(
            scratch.downloads().join(format!("{SPLIT_FILE}.part")),
            &scratch.apks[1][..half],
        )
        .unwrap();
        scratch
            .server
            .mock("GET", split.path)
            .match_header("range", format!("bytes={half}-").as_str())
            .with_status(206)
            .with_header(
                "content-range",
                &format!("bytes {half}-{}/{}", split.size - 1, split.size),
            )
            .with_body(&scratch.apks[1][half..])
            .create();

        let (result, events) = scratch.run();

        assert_eq!(result.unwrap(), scratch.version());
        let total = base.size + split.size;
        assert_eq!(events[0], format!("planned 2 files {total} bytes"));
        assert_eq!(
            events
                .iter()
                .filter(|event| event.starts_with("planned"))
                .count(),
            1,
            "{events:?}"
        );
        assert!(
            events.contains(&format!("progress {SPLIT_FILE} {0}/{0}", split.size)),
            "{events:?}"
        );
    }

    #[test]
    fn a_failed_plan_sends_no_event() {
        let mut scratch = Scratch::new("plan_failure", &no_terms());
        let delivery = scratch
            .server
            .mock("GET", delivery_path(u64::from(CODE)).as_str())
            .with_status(500)
            .expect(1)
            .create();
        let apks = scratch
            .server
            .mock("GET", Matcher::Regex("^/apk/".into()))
            .expect(0)
            .create();

        let (result, events) = scratch.run();

        assert!(matches!(result, Err(InstallError::Plan(_))), "{result:?}");
        assert!(events.is_empty(), "{events:?}");
        delivery.assert();
        apks.assert();
    }

    #[test]
    fn terms_not_accepted_stop_before_any_download() {
        let terms = [field(3, b"<p>Fake terms</p>"), field(7, b"fake-tos-token")].concat();
        let mut scratch = Scratch::new("terms", &terms);
        let (base, split) = (scratch.offered(0), scratch.offered(1));
        let delivery = scratch.plan(&base, &split).expect(0);
        let apks = scratch
            .server
            .mock("GET", Matcher::Regex("^/apk/".into()))
            .expect(0)
            .create();

        let (result, events) = scratch.run();

        assert_eq!(
            result.unwrap_err().to_string(),
            "Google Play terms not accepted: run \"bmac google terms\" to read them"
        );
        assert!(events.is_empty(), "{events:?}");
        assert!(!scratch.data.join("downloads").exists());
        delivery.assert();
        apks.assert();
    }
}
