// The items marked `cfg(debug_assertions)` talk to a plain-http mock standing in for Google Play, which only the
// debug-only endpoint override allows. Release test builds leave them out and run the rest.

use super::*;
use crate::launch::{self, Role, SUBSTITUTES_DIR};

#[test]
fn the_built_in_recipe_takes_libmaesdk_from_1_26_0_2s_version_code() {
    let substitutes = launch::substitute_files().unwrap();
    let found: Vec<_> = substitutes
        .iter()
        .map(|file| (file.role, file.version, file.version_code, file.library))
        .collect();
    assert_eq!(
        found,
        [(
            Role::Libmaesdk { from: "1.26.0.2" },
            "1.26.0.2",
            972_600_002,
            "libmaesdk.so"
        )]
    );
    assert_eq!(
        substitutes[0].file(),
        format!("{SUBSTITUTES_DIR}/1.26.0.2/libmaesdk.so")
    );
    assert_eq!(NATIVE_SPLIT, "config.arm64_v8a");
}

#[cfg(debug_assertions)]
mod mock {
    use std::fs;
    use std::io::{Cursor, Write as _};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use mockito::{Matcher, Mock, Server, ServerGuard};
    use sha2::{Digest as _, Sha256};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;
    use crate::keychain::{Key, MemoryStore, Secret};

    const VERSION_CODE: u64 = 972_600_002;
    const DELIVERY: &str =
        "/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc=972600002&fdcf=1&fdcf=2";
    const COOKIE_NAME: &str = "FakeDownloadAuth";
    const COOKIE_VALUE: &str = "fake-download-cookie-for-tests";
    const ACCOUNT_TOKEN: &str = "fake-account-token-for-tests";
    const TERMS: &str = "<p>Fake Play terms for tests</p>";
    const TOS_TOKEN: &str = "fake-tos-token-for-tests";
    const TOC_COOKIE: &str = "fake-toc-cookie-for-tests";
    const PLACED: &str = "launch-files/substitutes/1.26.0.2/libmaesdk.so";
    /// Larger than the split's other entries together, so a whole-split transfer would show.
    const PADDING: usize = 3_000_000;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("bmac-substitutes-{}-{test}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn placed(&self) -> PathBuf {
            self.0.join(PLACED)
        }

        /// Every path under the data folder, relative and sorted, folders included.
        fn listing(&self) -> Vec<String> {
            fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
                for entry in fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    out.push(
                        path.strip_prefix(root)
                            .unwrap()
                            .to_string_lossy()
                            .into_owned(),
                    );
                    if path.is_dir() {
                        walk(root, &path, out);
                    }
                }
            }
            let mut out = Vec::new();
            walk(&self.0, &self.0, &mut out);
            out.sort();
            out
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Larger than one ranged read of entry data, so the entry takes several. Not a real library.
    fn library() -> Vec<u8> {
        (0..2_500_000u32).map(|i| (i % 251) as u8).collect()
    }

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn substitute(bytes: &[u8]) -> SubstituteFile {
        SubstituteFile {
            role: Role::Libmaesdk { from: "1.26.0.2" },
            version: "1.26.0.2",
            version_code: VERSION_CODE,
            library: "libmaesdk.so",
            sha256: hex(bytes),
            size: Some(bytes.len() as u64),
        }
    }

    /// An arm64 split shaped like the real one: native libraries stored, not deflated, beside other entries.
    fn split_zip(library: &[u8]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, bytes) in [
            ("AndroidManifest.xml", b"not a real manifest".to_vec()),
            ("lib/arm64-v8a/libother.so", vec![7u8; PADDING]),
            ("lib/arm64-v8a/libmaesdk.so", library.to_vec()),
            ("resources.arsc", b"not real resources".to_vec()),
        ] {
            writer.start_file(name, stored).unwrap();
            writer.write_all(&bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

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

    /// A `ResponseWrapper` whose payload [1] holds `message` at `tag`.
    fn wrapper(tag: u64, message: &[u8]) -> Vec<u8> {
        field(1, &field(tag, message))
    }

    /// `deliveryResponse` [21]: a base at `/apk/base`, then a split `id` of `split_size` bytes at `/apk/split`.
    fn delivery_body(url: &str, split_id: &str, split_size: usize) -> Vec<u8> {
        let split = [
            field(1, split_id.as_bytes()),
            int(2, split_size as u64),
            field(5, format!("{url}/apk/split").as_bytes()),
        ]
        .concat();
        let data = [
            int(1, 30_000_000),
            field(3, format!("{url}/apk/base").as_bytes()),
            field(
                5,
                &[
                    field(1, COOKIE_NAME.as_bytes()),
                    field(2, COOKIE_VALUE.as_bytes()),
                ]
                .concat(),
            ),
            field(15, &split),
        ]
        .concat();
        wrapper(21, &[int(1, 1), field(2, &data)].concat())
    }

    struct Play {
        server: ServerGuard,
        accept: Mock,
        base: Mock,
        /// Every range asked of the split, as `(start, last)`.
        asked: Arc<Mutex<Vec<(usize, usize)>>>,
    }

    impl Play {
        fn new() -> Self {
            let mut server = Server::new();
            server
                .mock("POST", "/auth")
                .with_body("Auth=fake-androidmarket-auth-for-tests\nExpires=3600\n")
                .create();
            server.mock("GET", "/fdfe/userSettings").create();
            let accept = server
                .mock("POST", Matcher::Regex("acceptTos".into()))
                .expect(0)
                .create();
            let base = server.mock("GET", "/apk/base").expect(0).create();
            Self {
                server,
                accept,
                base,
                asked: Arc::default(),
            }
        }

        fn toc(&mut self, terms: bool) -> Mock {
            let parts = if terms {
                [
                    field(3, TERMS.as_bytes()),
                    field(7, TOS_TOKEN.as_bytes()),
                    field(22, TOC_COOKIE.as_bytes()),
                ]
                .concat()
            } else {
                field(22, TOC_COOKIE.as_bytes())
            };
            self.server
                .mock("GET", "/fdfe/toc")
                .with_body(wrapper(6, &parts))
                .create()
        }

        fn delivery(&mut self, split_id: &str, split: &[u8]) -> Mock {
            let body = delivery_body(&self.server.url(), split_id, split.len());
            self.server
                .mock("GET", DELIVERY)
                .with_body(body)
                .expect(1)
                .create()
        }

        /// Answers ranged requests for the split with the download cookie, recording each range; a request for
        /// the split without `Range` is counted apart, and none is expected.
        fn split(&mut self, zip: Vec<u8>) -> (Mock, Mock) {
            let zip = Arc::new(zip);
            let body = Arc::clone(&zip);
            let asked = Arc::clone(&self.asked);
            let ranged = self
                .server
                .mock("GET", "/apk/split")
                .match_header("range", Matcher::Regex(r"^bytes=\d+-\d+$".into()))
                .match_header("cookie", format!("{COOKIE_NAME}={COOKIE_VALUE}").as_str())
                .with_status(206)
                .expect_at_least(1)
                .with_header_from_request("content-range", move |request| {
                    let (start, last) = range(request);
                    format!("bytes {start}-{last}/{}", zip.len())
                })
                .with_body_from_request(move |request| {
                    let (start, last) = range(request);
                    asked.lock().unwrap().push((start, last));
                    body[start..=last].to_vec()
                })
                .create();
            let unranged = self
                .server
                .mock("GET", Matcher::Any)
                .match_header("range", Matcher::Missing)
                .expect(0)
                .create();
            (ranged, unranged)
        }

        fn google(&self) -> Google {
            Google {
                base: self.server.url(),
            }
        }

        fn transferred(&self) -> usize {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .map(|(start, last)| last - start + 1)
                .sum()
        }
    }

    fn range(request: &mockito::Request) -> (usize, usize) {
        let value = request.header("range")[0].to_str().unwrap().to_owned();
        let (start, last) = value
            .strip_prefix("bytes=")
            .and_then(|span| span.split_once('-'))
            .unwrap();
        (start.parse().unwrap(), last.parse().unwrap())
    }

    fn signed_in() -> MemoryStore {
        let store = MemoryStore::default();
        for (key, value) in [
            (Key::AccountToken, ACCOUNT_TOKEN),
            (Key::Email, "player@example.test"),
            (Key::AndroidId, "feedfacecafebeef"),
            (
                Key::CheckinConsistencyToken,
                "fake-consistency-token-for-tests",
            ),
        ] {
            store.set(key, &Secret::new(value)).unwrap();
        }
        store
    }

    struct Run {
        result: Result<(), FetchError>,
        events: Vec<(String, u64, u64)>,
    }

    fn run(
        play: &Play,
        store: &MemoryStore,
        scratch: &Scratch,
        substitutes: &[SubstituteFile],
    ) -> Run {
        let mut events = Vec::new();
        let result = fetch_substitutes(
            &Http::new(),
            &play.google(),
            store,
            &scratch.0,
            substitutes,
            &mut |event| {
                let Event::Progress {
                    archive,
                    done,
                    size,
                } = event;
                events.push((archive.to_owned(), done, size));
            },
            &AtomicBool::new(false),
        );
        Run { result, events }
    }

    /// Neither the error's text nor its `Debug` holds a URL, the cookie, the account token or the mock's address.
    fn assert_hides_secrets(error: &FetchError) {
        for text in [error.to_string(), format!("{error:?}")] {
            for secret in [
                "http",
                "127.0.0.1",
                "/apk/",
                COOKIE_NAME,
                COOKIE_VALUE,
                ACCOUNT_TOKEN,
                TOS_TOKEN,
            ] {
                assert!(!text.contains(secret), "{secret:?} leaked: {text}");
            }
        }
    }

    #[test]
    fn the_library_alone_is_read_by_ranges_and_placed() {
        let scratch = Scratch::new("success");
        let library = library();
        let zip = split_zip(&library);
        let mut play = Play::new();
        play.toc(false);
        let delivery = play.delivery(NATIVE_SPLIT, &zip);
        let (ranged, unranged) = play.split(zip.clone());
        let store = signed_in();

        let first = run(&play, &store, &scratch, &[substitute(&library)]);

        first.result.unwrap();
        assert_eq!(fs::read(scratch.placed()).unwrap(), library);
        assert_eq!(
            scratch.listing(),
            [
                "launch-files",
                "launch-files/substitutes",
                "launch-files/substitutes/1.26.0.2",
                PLACED,
            ]
        );
        let transferred = play.transferred();
        assert!(
            transferred < library.len() + 128 * 1024,
            "{transferred} bytes read of a {} byte split",
            zip.len()
        );
        assert!(transferred < zip.len() / 2, "{transferred}");
        let size = library.len() as u64;
        assert_eq!(
            first.events.last(),
            Some(&("libmaesdk.so".to_owned(), size, size))
        );
        assert!(first.events.windows(2).all(|pair| pair[0].1 <= pair[1].1));

        let again = run(&play, &store, &scratch, &[substitute(&library)]);
        again.result.unwrap();
        assert!(again.events.is_empty());
        for mock in [&delivery, &ranged, &unranged, &play.accept, &play.base] {
            mock.assert();
        }
    }

    #[test]
    fn a_plan_without_the_native_split_is_a_bad_plan_and_places_nothing() {
        let scratch = Scratch::new("no-split");
        let library = library();
        let zip = split_zip(&library);
        let mut play = Play::new();
        play.toc(false);
        let delivery = play.delivery("config.xxhdpi", &zip);
        let split = play.server.mock("GET", "/apk/split").expect(0).create();

        let error = run(&play, &signed_in(), &scratch, &[substitute(&library)])
            .result
            .unwrap_err();

        assert!(
            matches!(
                &error,
                FetchError::Plan {
                    file: "libmaesdk.so",
                    error: DeliveryError::BadPlan(_),
                    ..
                }
            ),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            "could not fetch libmaesdk from 1.26.0.2 (libmaesdk.so): Google Play's download plan is unusable: \
             it has no config.arm64_v8a split"
        );
        assert_hides_secrets(&error);
        assert!(
            scratch
                .listing()
                .iter()
                .all(|path| !path.contains("libmaesdk"))
        );
        for mock in [&delivery, &split, &play.accept, &play.base] {
            mock.assert();
        }
    }

    #[test]
    fn a_library_of_another_build_places_nothing_and_keeps_the_old_file() {
        let scratch = Scratch::new("wrong-hash");
        let library = library();
        let zip = split_zip(&library);
        let mut play = Play::new();
        play.toc(false);
        play.delivery(NATIVE_SPLIT, &zip);
        play.split(zip);
        fs::create_dir_all(scratch.placed().parent().unwrap()).unwrap();
        fs::write(scratch.placed(), b"an older build").unwrap();

        // Of the same size, so the entry is read whole and refused by its hash.
        let mut other = library.clone();
        other[1_000] ^= 1;
        let expected = substitute(&other);
        let error = run(&play, &signed_in(), &scratch, &[expected])
            .result
            .unwrap_err();

        assert!(
            matches!(
                error,
                FetchError::WrongBuild {
                    role: Role::Libmaesdk { from: "1.26.0.2" },
                    file: "libmaesdk.so"
                }
            ),
            "{error:?}"
        );
        assert_hides_secrets(&error);
        assert_eq!(fs::read(scratch.placed()).unwrap(), b"an older build");
        assert_eq!(
            scratch.listing(),
            [
                "launch-files",
                "launch-files/substitutes",
                "launch-files/substitutes/1.26.0.2",
                PLACED,
            ]
        );
    }

    #[test]
    fn while_google_asks_for_terms_nothing_is_accepted_or_fetched() {
        let scratch = Scratch::new("terms");
        let library = library();
        let mut play = Play::new();
        play.toc(true);
        let delivery = play
            .server
            .mock("GET", Matcher::Regex("delivery".into()))
            .expect(0)
            .create();
        let split = play.server.mock("GET", "/apk/split").expect(0).create();

        let error = run(&play, &signed_in(), &scratch, &[substitute(&library)])
            .result
            .unwrap_err();

        assert!(
            matches!(
                &error,
                FetchError::Plan {
                    error: DeliveryError::Setup(PlayError::TermsNotAccepted),
                    ..
                }
            ),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            "could not fetch libmaesdk from 1.26.0.2 (libmaesdk.so): Google Play terms not accepted: run \
             \"bmac google terms\" to read them"
        );
        assert_hides_secrets(&error);
        assert!(!scratch.0.join("launch-files").exists());
        for mock in [&delivery, &split, &play.accept, &play.base] {
            mock.assert();
        }
    }

    #[test]
    fn signed_out_it_asks_for_a_sign_in_and_sends_nothing() {
        let scratch = Scratch::new("signed-out");
        let mut server = Server::new();
        let any = server.mock("GET", Matcher::Any).expect(0).create();
        let posts = server.mock("POST", Matcher::Any).expect(0).create();
        let google = Google { base: server.url() };
        let library = library();

        let error = fetch_substitutes(
            &Http::new(),
            &google,
            &MemoryStore::default(),
            &scratch.0,
            &[substitute(&library)],
            &mut |_| {},
            &AtomicBool::new(false),
        )
        .unwrap_err();

        assert!(
            matches!(
                error,
                FetchError::SignInNeeded {
                    file: "libmaesdk.so",
                    ..
                }
            ),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            "a Google sign-in is needed for the rest of the launch files: libmaesdk from 1.26.0.2 (libmaesdk.so)"
        );
        any.assert();
        posts.assert();
    }

    #[test]
    fn a_library_in_place_needs_no_account_and_no_request() {
        let scratch = Scratch::new("in-place");
        let library = library();
        fs::create_dir_all(scratch.placed().parent().unwrap()).unwrap();
        fs::write(scratch.placed(), &library).unwrap();
        let mut server = Server::new();
        let any = server.mock("GET", Matcher::Any).expect(0).create();
        let google = Google { base: server.url() };

        fetch_substitutes(
            &Http::new(),
            &google,
            &MemoryStore::default(),
            &scratch.0,
            &[substitute(&library), substitute(&library)],
            &mut |_| panic!("no progress expected"),
            &AtomicBool::new(false),
        )
        .unwrap();
        any.assert();
    }

    #[test]
    fn a_damaged_split_places_nothing_and_leaves_no_temp_file() {
        let scratch = Scratch::new("damaged");
        let library = library();
        let mut zip = split_zip(&library);
        // The end of central directory record's signature: without it the file is not a zip.
        let end = zip.len() - 22;
        zip[end] ^= 0xff;
        let mut play = Play::new();
        play.toc(false);
        play.delivery(NATIVE_SPLIT, &zip);
        play.split(zip);

        let error = run(&play, &signed_in(), &scratch, &[substitute(&library)])
            .result
            .unwrap_err();

        assert!(
            matches!(
                error,
                FetchError::Entry {
                    error: remote::RemoteZipError::NotAZip,
                    ..
                }
            ),
            "{error:?}"
        );
        assert_hides_secrets(&error);
        assert_eq!(
            scratch.listing(),
            [
                "launch-files",
                "launch-files/substitutes",
                "launch-files/substitutes/1.26.0.2",
            ]
        );
    }

    #[test]
    fn a_linked_substitutes_folder_is_refused_before_any_request_or_write() {
        let library = library();
        for (case, linked) in [
            ("linked-substitutes", "launch-files/substitutes"),
            ("linked-version", "launch-files/substitutes/1.26.0.2"),
        ] {
            let scratch = Scratch::new(case);
            let elsewhere = scratch.0.join("elsewhere");
            fs::create_dir_all(&elsewhere).unwrap();
            let link = scratch.0.join(linked);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
            let mut server = Server::new();
            let any = server.mock("GET", Matcher::Any).expect(0).create();
            let posts = server.mock("POST", Matcher::Any).expect(0).create();
            let google = Google { base: server.url() };

            let error = fetch_substitutes(
                &Http::new(),
                &google,
                &signed_in(),
                &scratch.0,
                &[substitute(&library)],
                &mut |_| {},
                &AtomicBool::new(false),
            )
            .unwrap_err();

            assert!(
                matches!(&error, FetchError::LinkedFolder { path } if *path == link),
                "{case}: {error:?}"
            );
            assert_eq!(
                error.to_string(),
                format!(
                    "{} is a symbolic link; bmac writes launch files only to a real folder",
                    link.display()
                )
            );
            assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0, "{case}");
            any.assert();
            posts.assert();
        }
    }

    #[test]
    fn substitutes_that_disagree_on_a_build_are_refused_before_any_request() {
        let scratch = Scratch::new("conflict");
        let mut server = Server::new();
        let any = server.mock("GET", Matcher::Any).expect(0).create();
        let google = Google { base: server.url() };

        let error = fetch_substitutes(
            &Http::new(),
            &google,
            &signed_in(),
            &scratch.0,
            &[substitute(b"one build"), substitute(b"another build")],
            &mut |_| {},
            &AtomicBool::new(false),
        )
        .unwrap_err();

        assert!(
            matches!(
                error,
                FetchError::ConflictingRecipes {
                    file: "libmaesdk.so"
                }
            ),
            "{error:?}"
        );
        any.assert();
    }
}
