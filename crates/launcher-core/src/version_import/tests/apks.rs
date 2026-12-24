//! [`import_apks`] with synthetic APKs from `apk::fixture` against a mock Google. The APKs carry the signature of the
//! fixtures' trusted signer, but for the tests about signatures.

use std::os::unix::fs::FileExt;

use mockito::{Matcher, Mock, ServerGuard};
use prost::Message;

use super::*;
use crate::apk::extract::{ExtractError, extract_version};
use crate::apk::fixture::{
    Entry, KeyKind, Patch, SPLIT, Scheme, Signer, patch_entry, trusted_signer, zip_entries,
};
use crate::apk::signature::SignedApk;
use crate::endpoints::Google;
use crate::google::play::PlayError;
use crate::google::play::delivery::{self, DeliveryError, Plan};
use crate::google::proto::play::{
    AndroidAppDeliveryData, DeliveryResponse, Payload, ResponseWrapper, SplitDeliveryData,
    TocResponse,
};
use crate::http::{Http, HttpError};
use crate::keychain::{self, Corrupt, Key, MemoryStore, Secret, TokenStore};
use crate::version_import::apks::{ApkImportError, extract_signed, import_apks, import_with};

const CODE: u32 = 972_607_101;
const OTHER_VERSION: &str = "1.21.60.10";
const OTHER_CODE: u32 = 972_106_010;
const LIBRARY: &[u8] = b"not a real library";

type Outcome = Result<String, ApkImportError>;

/// Google's answers for a signed-in account that owns the game, as far as each test does not replace them.
struct Play {
    server: ServerGuard,
    store: MemoryStore,
}

fn wrapped(payload: Payload) -> Vec<u8> {
    let wrapper = ResponseWrapper {
        payload: Some(payload),
        ..Default::default()
    };
    wrapper.encode_to_vec()
}

fn delivered(response: DeliveryResponse) -> Vec<u8> {
    wrapped(Payload {
        delivery_response: Some(response),
        ..Default::default()
    })
}

/// An offer whose splits all depend on the device.
fn offered() -> Vec<u8> {
    offered_with(&[SPLIT, "config.en", "config.xxhdpi"])
}

fn offered_with(splits: &[&str]) -> Vec<u8> {
    let url = Some("https://play.example.test/fake-url".to_owned());
    let split = |id: &&str| SplitDeliveryData {
        id: Some((*id).to_owned()),
        download_size: Some(1),
        download_url: url.clone(),
        ..Default::default()
    };
    delivered(DeliveryResponse {
        app_delivery_data: Some(AndroidAppDeliveryData {
            download_size: Some(1),
            download_url: url.clone(),
            split_delivery_data: splits.iter().map(split).collect(),
            ..Default::default()
        }),
        ..Default::default()
    })
}

fn toc(toc: TocResponse) -> Vec<u8> {
    wrapped(Payload {
        toc_response: Some(toc),
        ..Default::default()
    })
}

impl Play {
    /// Signed in, with every answer but delivery's.
    fn new() -> Self {
        Self::answering(200, "Auth=fake-auth\n", TocResponse::default())
    }

    fn answering(auth_status: usize, auth: &str, terms: TocResponse) -> Self {
        let mut server = mockito::Server::new();
        server
            .mock("POST", "/auth")
            .with_status(auth_status)
            .with_body(auth)
            .create();
        server.mock("GET", "/fdfe/userSettings").create();
        server
            .mock("GET", "/fdfe/toc")
            .with_body(toc(terms))
            .create();
        let store = MemoryStore::default();
        for (key, value) in [
            (Key::AccountToken, "fake-account-token"),
            (Key::Email, "player@example.test"),
            (Key::AndroidId, "feedfacecafebeef"),
        ] {
            store.set(key, &Secret::new(value)).unwrap();
        }
        Self { server, store }
    }

    /// Google offers the version code [`CODE`] and no other.
    fn licensed() -> Self {
        Self::new().offering()
    }

    fn offering(self) -> Self {
        self.delivering(200, &offered())
    }

    fn delivering(mut self, status: usize, body: &[u8]) -> Self {
        self.delivery(CODE)
            .with_status(status)
            .with_body(body)
            .create();
        self
    }

    fn delivery(&mut self, code: u32) -> Mock {
        let path =
            format!("/fdfe/delivery?doc=com.mojang.minecraftpe&ot=1&vc={code}&fdcf=1&fdcf=2");
        self.server.mock("GET", path.as_str())
    }

    /// Fails when it is asserted after any request to Google.
    fn silent(&mut self) -> [Mock; 2] {
        ["GET", "POST"].map(|method| self.server.mock(method, Matcher::Any).expect(0).create())
    }

    fn google(&self) -> Google {
        Google {
            base: self.server.url(),
        }
    }

    fn plan(&self, code: u64) -> Result<Plan, DeliveryError> {
        delivery::plan(&Http::new(), &self.google(), &self.store, code)
    }

    fn import(&self, s: &Scratch, apks: &[PathBuf]) -> Outcome {
        import_apks(&Http::new(), &self.google(), &self.store, &s.data(), apks)
    }

    fn import_hooked(
        &self,
        s: &Scratch,
        apks: &[PathBuf],
        lock_wait: Duration,
        reached: &mut dyn FnMut(Step),
    ) -> Outcome {
        let free = &install::free_space;
        import_with(
            &|code| self.plan(code),
            &s.data(),
            apks,
            free,
            lock_wait,
            reached,
        )
    }

    fn import_at(&self, s: &Scratch, apks: &[PathBuf], step: Step, act: impl FnOnce()) -> Outcome {
        let mut act = Some(act);
        self.import_hooked(s, apks, LOCK_WAIT, &mut |reached| {
            if reached == step
                && let Some(act) = act.take()
            {
                act();
            }
        })
    }
}

fn of_code(manifest: Manifest, code: u32) -> Manifest {
    manifest.with("versionCode", true, Value::Int(code))
}

fn base_manifest(version: &str, code: u32) -> Manifest {
    of_code(manifest(GAME, version), code)
}

fn split_manifest(split: &str, code: u32) -> Manifest {
    let manifest = Manifest::split(Encoding::Utf16, split);
    of_code(
        manifest.with("package", false, Value::Str(GAME.to_owned())),
        code,
    )
}

/// A signed APK.
fn apk(manifest: &Manifest, entries: &[Entry<'_>]) -> Vec<u8> {
    trusted_signer().sign(&unsigned_apk(manifest, entries))
}

fn unsigned_apk(manifest: &Manifest, entries: &[Entry<'_>]) -> Vec<u8> {
    let axml = manifest.to_axml();
    let mut all = vec![Entry::File(MANIFEST_ENTRY, &axml)];
    all.extend_from_slice(entries);
    zip_entries(&all)
}

fn base_apk(version: &str, code: u32) -> Vec<u8> {
    let entries = [
        Entry::File("assets/a.json", b"{}"),
        Entry::File("res/raw/b.json", b"[]"),
        Entry::File("classes.dex", b"not used"),
    ];
    apk(&base_manifest(version, code), &entries)
}

fn split_apk(code: u32) -> Vec<u8> {
    apk(
        &split_manifest(SPLIT, code),
        &[Entry::File(GAME_LIBRARY, LIBRARY)],
    )
}

impl Scratch {
    fn apk(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join("apks").join(name);
        write(&path, bytes);
        path
    }

    /// The base APK of [`VERSION`] and its arm64 split.
    fn apks(&self) -> [PathBuf; 2] {
        [
            self.apk("base.apk", &base_apk(VERSION, CODE)),
            self.apk("split.apk", &split_apk(CODE)),
        ]
    }

    fn assert_nothing_written(&self) {
        assert!(!self.data().exists());
    }
}

fn message(result: Outcome) -> String {
    result.unwrap_err().to_string()
}

fn assert_changed(result: &Outcome, case: &str) {
    assert!(
        matches!(result, Err(ApkImportError::Import(ImportError::Changed))),
        "{case}: {result:?}"
    );
}

#[test]
fn a_base_and_its_split_are_installed_as_the_version_the_base_names() {
    for reversed in [false, true] {
        let s = Scratch::new(&format!("apks-install-{reversed}"));
        let mut play = Play::new();
        let asked = play.delivery(CODE).with_body(offered()).expect(1).create();
        let mut apks = s.apks();
        if reversed {
            apks.reverse();
        }
        let before = state(&s.0.join("apks"));

        assert_eq!(play.import(&s, &apks).unwrap(), VERSION);

        asked.assert();
        assert_eq!(state(&s.0.join("apks")), before);
        assert_eq!(s.installed(), [VERSION]);
        assert_eq!(s.in_versions(), [VERSION]);
        let files: BTreeMap<_, _> = tree(&s.versions().join(VERSION))
            .into_iter()
            .filter_map(|(path, bytes)| Some((path, bytes?)))
            .collect();
        let expected = [
            (MANIFEST_ENTRY, base_manifest(VERSION, CODE).to_axml()),
            ("assets/a.json", b"{}".to_vec()),
            ("assets/b.json", b"[]".to_vec()),
            (GAME_LIBRARY, LIBRARY.to_vec()),
        ];
        assert_eq!(
            files,
            expected
                .map(|(path, bytes)| (path.to_owned(), bytes))
                .into()
        );
    }
}

/// The point of the import: whatever Google Play answers but an offer of this version, nothing is written.
#[test]
fn without_google_plays_offer_nothing_is_written_and_the_reason_is_named() {
    type Google = fn() -> Play;
    let sign_in = "sign in to Google first: ";
    let not_offered = "Google Play offers no download of this version to this account: ";
    let odd = "Google Play did not confirm that the signed-in account may download this version: ";
    // Where delivery offers the version, only the step before it can be what stops the import.
    let cases: [(&str, Google, &str); 15] = [
        (
            "signed-out",
            || Play {
                store: MemoryStore::default(),
                ..Play::licensed()
            },
            sign_in,
        ),
        (
            "no-check-in",
            || {
                let play = Play::licensed();
                assert!(play.store.delete(Key::AndroidId).unwrap());
                play
            },
            sign_in,
        ),
        (
            "expired",
            || {
                let error = "Error=BadAuthentication\n";
                Play::answering(403, error, TocResponse::default()).offering()
            },
            sign_in,
        ),
        (
            "sign-in-refused",
            || Play::answering(403, "Error=NeedsBrowser\n", TocResponse::default()).offering(),
            sign_in,
        ),
        (
            "unauthorized",
            || Play::new().delivering(401, &offered()),
            sign_in,
        ),
        (
            "terms",
            || {
                let terms = TocResponse {
                    tos_content: Some("Fake terms".to_owned()),
                    tos_token: Some("fake-tos-token".to_owned()),
                    ..Default::default()
                };
                Play::answering(200, "Auth=fake-auth\n", terms).offering()
            },
            "Google Play terms not accepted: ",
        ),
        (
            "not-purchased",
            || {
                let status = Some(3);
                let app_delivery_data = None;
                let refusal = DeliveryResponse {
                    status,
                    app_delivery_data,
                };
                Play::new().delivering(200, &delivered(refusal))
            },
            not_offered,
        ),
        (
            "empty-body",
            || Play::new().delivering(200, b""),
            not_offered,
        ),
        (
            "success-without-a-file",
            || {
                let success = DeliveryResponse {
                    status: Some(1),
                    app_delivery_data: Some(AndroidAppDeliveryData::default()),
                };
                Play::new().delivering(200, &delivered(success))
            },
            not_offered,
        ),
        (
            "file-without-a-size",
            || {
                let data = AndroidAppDeliveryData {
                    download_url: Some("https://play.example.test/fake-url".to_owned()),
                    ..Default::default()
                };
                let answer = DeliveryResponse {
                    status: Some(1),
                    app_delivery_data: Some(data),
                };
                Play::new().delivering(200, &delivered(answer))
            },
            odd,
        ),
        ("a-web-page", || Play::new().delivering(200, b"<html>"), odd),
        (
            "cut-short",
            || {
                let offered = offered();
                Play::new().delivering(200, &offered[..offered.len() - 1])
            },
            odd,
        ),
        (
            "server-error",
            || Play::new().delivering(503, &offered()),
            odd,
        ),
        (
            "not-a-plain-ok",
            || Play::new().delivering(201, &offered()),
            odd,
        ),
        (
            "other-version-only",
            || {
                let mut play = Play::new().delivering(200, &delivered(DeliveryResponse::default()));
                play.delivery(OTHER_CODE).with_body(offered()).create();
                play
            },
            not_offered,
        ),
    ];
    for (case, google, expected) in cases {
        let s = Scratch::new(&format!("apks-refused-{case}"));
        let mut play = google();
        let accept = play
            .server
            .mock("POST", "/fdfe/acceptTos")
            .expect(0)
            .create();
        let result = play.import(&s, &s.apks());
        assert!(
            matches!(result, Err(ApkImportError::Licence(_))),
            "{case}: {result:?}"
        );
        let shown = format!("{result:?}");
        let message = message(result);
        assert!(message.starts_with(expected), "{case}: {message}");
        for secret in ["fake-", "http", "feedface", "example.test"] {
            assert!(!message.contains(secret), "{case}: {message}");
            assert!(!shown.contains(secret), "{case}: {shown}");
        }
        s.assert_nothing_written();
        accept.assert();
    }
}

#[test]
fn no_connection_and_a_timeout_refuse_the_import_with_a_message_of_their_own() {
    let s = Scratch::new("apks-offline");
    let play = Play::licensed();
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let google = Google {
        base: format!("http://{closed}"),
    };
    let offline = import_apks(&Http::new(), &google, &play.store, &s.data(), &s.apks());
    let expected = "no connection to Google Play, which has to confirm that the signed-in account may download this \
                    version ";
    let offline = message(offline);
    assert!(offline.starts_with(expected), "{offline}");
    assert!(!offline.contains("127.0.0.1"), "{offline}");

    for error in [
        DeliveryError::Setup(PlayError::Http(HttpError::Timeout)),
        DeliveryError::Request(PlayError::Http(HttpError::Timeout)),
        DeliveryError::Request(PlayError::Http(HttpError::Io(
            io::ErrorKind::ConnectionReset,
        ))),
    ] {
        let result = import_with(
            &|_| Err(error.clone()),
            &s.data(),
            &s.apks(),
            &install::free_space,
            LOCK_WAIT,
            &mut |_| {},
        );
        let message = message(result);
        assert!(message.starts_with(expected), "{message}");
    }
    s.assert_nothing_written();
}

#[test]
fn an_offer_of_another_version_does_not_count() {
    let s = Scratch::new("apks-other-offer");
    let mut play = Play::licensed();
    play.delivery(OTHER_CODE).with_body(offered()).create();
    let result = import_with(
        &|code| {
            assert_eq!(code, u64::from(CODE));
            play.plan(u64::from(OTHER_CODE))
        },
        &s.data(),
        &s.apks(),
        &install::free_space,
        LOCK_WAIT,
        &mut |_| {},
    );
    assert_eq!(
        message(result),
        "Google Play did not confirm that the signed-in account may download this version: Google Play's download \
         plan is unusable: it is for another version"
    );
    s.assert_nothing_written();
}

#[test]
fn nothing_is_written_before_google_has_answered() {
    let s = Scratch::new("apks-order");
    let play = Play::licensed();
    let mut steps = Vec::new();
    let result = import_with(
        &|code| {
            s.assert_nothing_written();
            play.plan(code)
        },
        &s.data(),
        &s.apks(),
        &install::free_space,
        LOCK_WAIT,
        &mut |step| {
            if step == Step::Planned {
                s.assert_nothing_written();
            }
            assert!(s.installed().is_empty(), "{step:?}");
            steps.push(step);
        },
    );
    assert_eq!(result.unwrap(), VERSION);
    assert_eq!(
        steps,
        [Step::Planned, Step::AllCopied, Step::Checked, Step::Placing]
    );
}

/// The split's name is the one in its manifest, whatever its file is called.
#[test]
fn a_split_google_play_delivers_to_every_device_must_be_among_the_files() {
    for pack in ["install_pack", "another_pack"] {
        let s = Scratch::new(&format!("apks-pack-{pack}"));
        let play = Play::new().delivering(200, &offered_with(&["config.en", pack, SPLIT]));
        let own_split = format!("{pack}.config.xxhdpi");
        let offer = offered_with(&[pack, &own_split, SPLIT]);
        let with_own_split = Play::new().delivering(200, &offer);
        let [base, split] = s.apks();
        let assets = [Entry::File("assets/pack.json", b"{}")];
        let of = |name: &str| apk(&split_manifest(name, CODE), &assets);
        let named_like_it = s.apk(&format!("split_{pack}.apk"), &of("config.en"));
        let refused = format!(
            "Google Play delivers this version with the split {pack}, but none of the APKs has that split name in its \
             manifest; add that APK, called split_{pack}.apk in a download"
        );
        let short = [base.clone(), split.clone()];
        for apks in [&short[..], &[base.clone(), split.clone(), named_like_it]] {
            assert_eq!(message(play.import(&s, apks)), refused);
            s.assert_nothing_written();
        }

        // The pack's own split for a screen, left out or another device's.
        let other_screen = apk(&split_manifest(&format!("{pack}.config.xhdpi"), CODE), &[]);
        let other_screen = s.apk("y.apk", &other_screen);
        let pack = s.apk("x.apk", &of(pack));
        let set = [base.clone(), split.clone(), pack.clone(), other_screen];
        for apks in [&set[..3], &set] {
            assert_eq!(with_own_split.import(&s, apks).unwrap(), VERSION);
            installed::delete(&s.data(), VERSION).unwrap();
        }

        assert!(
            message(play.import(&s, &[base.clone(), pack.clone()]))
                .starts_with("the APKs have no lib/arm64-v8a/libminecraftpe.so; ")
        );
        assert_eq!(play.import(&s, &[pack, base, split]).unwrap(), VERSION);
        assert!(s.versions().join(VERSION).join("assets/pack.json").exists());
    }
}

#[test]
fn a_version_code_no_app_can_have_is_refused_without_asking_google() {
    let s = Scratch::new("apks-code");
    for code in [0, 1 << 31, u32::MAX] {
        let mut play = Play::new();
        let silent = play.silent();
        let apks = [
            s.apk("base.apk", &base_apk(VERSION, code)),
            s.apk("split.apk", &split_apk(code)),
        ];
        assert_eq!(
            message(play.import(&s, &apks)),
            format!("the base APK's versionCode {code} is not one an app can have")
        );
        silent.iter().for_each(Mock::assert);
    }
    s.assert_nothing_written();
    for code in [1, (1 << 31) - 1] {
        let s = Scratch::new(&format!("apks-code-{code}"));
        let mut play = Play::new();
        play.delivery(code).with_body(offered()).create();
        let apks = [
            s.apk("base.apk", &base_apk(VERSION, code)),
            s.apk("split.apk", &split_apk(code)),
        ];
        assert_eq!(play.import(&s, &apks).unwrap(), VERSION);
    }
}

/// A Keychain that will not be read.
struct Unreadable;

impl TokenStore for Unreadable {
    fn get(&self, _: Key) -> Result<Option<Secret>, keychain::Error> {
        Err(keychain::Error::Corrupt(Corrupt::NotUtf8))
    }

    fn set(&self, _: Key, _: &Secret) -> Result<(), keychain::Error> {
        Err(keychain::Error::Corrupt(Corrupt::NotUtf8))
    }

    fn delete(&self, _: Key) -> Result<bool, keychain::Error> {
        Err(keychain::Error::Corrupt(Corrupt::NotUtf8))
    }
}

#[test]
fn a_token_store_that_cannot_be_read_is_not_blamed_on_google() {
    let s = Scratch::new("apks-store");
    let mut play = Play::new();
    let silent = play.silent();
    let result = import_apks(
        &Http::new(),
        &play.google(),
        &Unreadable,
        &s.data(),
        &s.apks(),
    );
    assert_eq!(
        message(result),
        "bmac could not read or save its Google sign-in, so it could not check with Google Play that the account may \
         download this version: bmac's Keychain item is unreadable: not UTF-8"
    );
    s.assert_nothing_written();
    silent.iter().for_each(Mock::assert);
}

#[test]
fn files_that_are_no_game_version_are_refused_and_leave_nothing() {
    let named = |package: &str| {
        let manifest = base_manifest(VERSION, CODE);
        apk(
            &manifest.with("package", false, Value::Str(package.to_owned())),
            &[Entry::File(GAME_LIBRARY, LIBRARY)],
        )
    };
    let (base, split) = (base_apk(VERSION, CODE), split_apk(CODE));
    let hostile = |entry: Entry<'_>, patch: Option<(&str, Patch<'_>)>| {
        let mut bytes = unsigned_apk(
            &split_manifest(SPLIT, CODE),
            &[Entry::File(GAME_LIBRARY, LIBRARY), entry],
        );
        if let Some((name, patch)) = patch {
            patch_entry(&mut bytes, name, patch);
        }
        trusted_signer().sign(&bytes)
    };
    let mut damaged = unsigned_apk(
        &split_manifest(SPLIT, CODE),
        &[Entry::File(GAME_LIBRARY, LIBRARY)],
    );
    let at = damaged.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    damaged[at - 1] ^= 0xff;
    let damaged = trusted_signer().sign(&damaged);
    let other_split = apk(
        &split_manifest("config.x86_64", CODE),
        &[Entry::File("lib/x86_64/libminecraftpe.so", LIBRARY)],
    );
    let cases: Vec<(&str, Vec<Vec<u8>>, &str)> = vec![
        ("nothing", vec![], "no APK was given"),
        (
            "no-split",
            vec![base.clone()],
            "the APKs have no lib/arm64-v8a/libminecraftpe.so; add the arm64-v8a split APK of the same version",
        ),
        (
            "other-cpu",
            vec![base.clone(), other_split],
            "the APKs have no lib/arm64-v8a/libminecraftpe.so; add the arm64-v8a split APK of the same version",
        ),
        (
            "two-versions",
            vec![base.clone(), split_apk(OTHER_CODE)],
            "APK 2 has a different versionCode from the base APK",
        ),
        (
            "other-app",
            vec![named(fixture::PACKAGE)],
            "the base APK's package is org.example.bmacfixture; bmac imports APKs of com.mojang.minecraftpe only",
        ),
        // Google Play is asked about com.mojang.minecraftpe, whose version code says nothing about this one's.
        (
            "trial",
            vec![named(GAME_PACKAGES[1])],
            "the base APK's package is com.mojang.minecrafttrialpe; bmac imports APKs of com.mojang.minecraftpe only",
        ),
        (
            "no-base",
            vec![split.clone()],
            "none of the APKs is a base APK",
        ),
        (
            "two-bases",
            vec![
                base.clone(),
                split.clone(),
                base_apk(OTHER_VERSION, OTHER_CODE),
            ],
            "more than one of the APKs is a base APK",
        ),
        (
            "base-twice",
            vec![base.clone(), split.clone(), base.clone()],
            "more than one of the APKs is a base APK",
        ),
        (
            "split-twice",
            vec![base.clone(), split.clone(), split.clone()],
            "APK 3 repeats a split that an earlier APK has",
        ),
        (
            "not-a-zip",
            vec![base.clone(), b"PK".to_vec()],
            "APK 2: the APK is not a readable zip file: ",
        ),
        (
            "cut-short",
            vec![base.clone(), split[..split.len() / 2].to_vec()],
            "APK 2: the APK is not a readable zip file: ",
        ),
        (
            "damaged",
            vec![base.clone(), damaged],
            "entry 2 of APK 2: could not be read: its zip data is damaged or inconsistent",
        ),
        (
            "leaves-the-folder",
            vec![
                base.clone(),
                hostile(
                    Entry::File("assets/xx/xx/xx/evil", b""),
                    Some((
                        "assets/xx/xx/xx/evil",
                        Patch::Rename(b"assets/../../../evil"),
                    )),
                ),
            ],
            "entry 3 of APK 2: the name has a . or .. path component",
        ),
        (
            "link",
            vec![
                base.clone(),
                hostile(Entry::Symlink("assets/x", "/etc"), None),
            ],
            "entry 3 of APK 2: is a symbolic link",
        ),
        (
            "bomb",
            vec![
                base.clone(),
                hostile(
                    Entry::File("assets/x", &[0; 4096]),
                    Some(("assets/x", Patch::DeclaredSize(16))),
                ),
            ],
            "entry 3 of APK 2: ",
        ),
        (
            "same-file-in-two-apks",
            vec![
                base.clone(),
                hostile(Entry::File("assets/A.json", b""), None),
            ],
            "entry 3 of APK 2 would overwrite another entry's file",
        ),
        (
            "bad-name",
            vec![base_apk("1.0+2", CODE), split.clone()],
            "not a game version bmac can import: its version name is not a plain name",
        ),
        (
            "no-name",
            vec![
                apk(&base_manifest(VERSION, CODE).without("versionName"), &[]),
                split.clone(),
            ],
            "the base APK has no versionName",
        ),
    ];
    let play = Play::licensed();
    for (case, files, expected) in cases {
        let s = Scratch::new(&format!("apks-no-game-{case}"));
        let apks: Vec<PathBuf> = files
            .iter()
            .enumerate()
            .map(|(n, bytes)| s.apk(&format!("{n}.apk"), bytes))
            .collect();
        fs::create_dir_all(s.0.join("apks")).unwrap();
        let before = walk(&s.0.join("apks")).len();
        let message = message(play.import(&s, &apks));
        assert!(message.starts_with(expected), "{case}: {message}");
        assert_eq!(s.in_versions(), [""; 0], "{case}");
        assert!(!s.0.join("evil").exists() && !s.data().join("evil").exists());
        for (path, bytes) in apks.iter().zip(&files) {
            assert_eq!(&fs::read(path).unwrap(), bytes, "{case}");
        }
        assert_eq!(walk(&s.0.join("apks")).len(), before, "{case}");
    }
}

#[test]
fn what_is_not_a_readable_file_is_named_by_its_place_without_asking_google() {
    let s = Scratch::new("apks-not-a-file");
    let mut play = Play::new();
    let silent = play.silent();
    let [base, split] = s.apks();
    let (folder, pipe, gone) = (s.0.join("folder"), s.0.join("pipe"), s.0.join("gone"));
    fs::create_dir(&folder).unwrap();
    run("/usr/bin/mkfifo", &[], &pipe);
    fs::set_permissions(&split, Permissions::from_mode(0o000)).unwrap();
    for (path, why) in [
        (folder, "it is not a file"),
        (pipe, "it is not a file"),
        (gone, "No such file or directory (os error 2)"),
        (split, "Permission denied (os error 13)"),
    ] {
        assert_eq!(
            message(play.import(&s, &[base.clone(), path])),
            format!("could not open APK 2: {why}")
        );
    }
    s.assert_nothing_written();
    silent.iter().for_each(Mock::assert);
}

#[test]
fn an_installed_version_is_refused_without_asking_google_and_kept() {
    let s = Scratch::new("apks-installed");
    let installed = s.versions().join(VERSION);
    fill(&installed, &manifest(GAME, VERSION));
    let before = state(&s.versions());
    let mut play = Play::new();
    let silent = play.silent();
    let result = play.import(&s, &s.apks());
    assert!(
        matches!(&result, Err(ApkImportError::Import(ImportError::AlreadyInstalled { version })) if version == VERSION),
        "{result:?}"
    );
    assert_eq!(state(&s.versions()), before);
    silent.iter().for_each(Mock::assert);
}

#[test]
fn an_incomplete_version_folder_is_replaced_once_the_version_is_whole() {
    let s = Scratch::new("apks-incomplete");
    let old = s.versions().join(VERSION).join("assets/old");
    write(&old, b"half");
    let [base, split] = s.apks();
    let play = Play::licensed();
    message(play.import(&s, std::slice::from_ref(&base)));
    assert_eq!(fs::read(&old).unwrap(), b"half");
    assert_eq!(play.import(&s, &[base, split]).unwrap(), VERSION);
    assert_eq!(s.in_versions(), [VERSION]);
    assert!(!old.exists());
}

/// The import would delete the incomplete version folder with the APKs in it.
#[test]
fn apks_in_the_versions_folder_are_refused_and_kept() {
    let s = Scratch::new("apks-overlap");
    let half = s.versions().join(VERSION);
    let apks = [half.join("base.apk"), half.join("split.apk")];
    write(&apks[0], &base_apk(VERSION, CODE));
    write(&apks[1], &split_apk(CODE));
    let before = state(&s.versions());
    let play = Play::licensed();
    symlink(&half, s.0.join("link")).unwrap();
    let linked = ["base.apk", "split.apk"].map(|name| s.0.join("link").join(name));
    for apks in [apks, linked] {
        assert_eq!(
            message(play.import(&s, &apks)),
            "an APK is in bmac's versions folder, which bmac cleans up; move it elsewhere first"
        );
        assert_eq!(state(&s.versions()), before);
    }
}

#[test]
fn a_linked_folder_of_bmacs_is_refused() {
    let s = Scratch::new("apks-linked");
    let play = Play::licensed();
    let real = s.0.join("real");
    fs::create_dir(&real).unwrap();
    let refused = |folder| {
        let result = play.import(&s, &s.apks());
        assert!(
            matches!(&result, Err(ApkImportError::Import(ImportError::LinkedFolder { folder: f })) if *f == folder),
            "{result:?}"
        );
        assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
    };
    symlink(&real, s.data()).unwrap();
    refused("data");
    fs::remove_file(s.data()).unwrap();
    fs::create_dir(s.data()).unwrap();
    symlink(&real, s.versions()).unwrap();
    refused("versions");
    fs::remove_file(s.versions()).unwrap();
    fs::create_dir(s.versions()).unwrap();
    symlink(&real, s.versions().join(VERSION)).unwrap();
    refused("version");
}

#[test]
fn files_that_change_after_the_first_look_are_refused() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 6] = [
        ("other-library", |apks| {
            let entries = [Entry::File(GAME_LIBRARY, b"not the same library")];
            let split = apk(&split_manifest(SPLIT, CODE), &entries);
            fs::write(apks.join("split.apk"), split).unwrap();
        }),
        ("other-version", |apks| {
            fs::write(apks.join("base.apk"), base_apk(OTHER_VERSION, OTHER_CODE)).unwrap();
            fs::write(apks.join("split.apk"), split_apk(OTHER_CODE)).unwrap();
        }),
        ("replaced", |apks| {
            fs::write(apks.join("new"), split_apk(CODE)).unwrap();
            fs::rename(apks.join("new"), apks.join("split.apk")).unwrap();
        }),
        ("cut-short", |apks| {
            let file = File::options()
                .write(true)
                .open(apks.join("split.apk"))
                .unwrap();
            file.set_len(10).unwrap();
        }),
        ("removed", |apks| {
            fs::remove_file(apks.join("base.apk")).unwrap()
        }),
        ("folder-gone", |apks| {
            fs::rename(apks, apks.with_extension("away")).unwrap()
        }),
    ];
    let play = Play::licensed();
    for (case, change) in changes {
        for step in [Step::Planned, Step::AllCopied] {
            let s = Scratch::new(&format!("apks-change-{case}-{step:?}"));
            let result = play.import_at(&s, &s.apks(), step, || change(&s.0.join("apks")));
            assert_changed(&result, &format!("{case} at {step:?}"));
            assert_eq!(s.in_versions(), [""; 0], "{case} at {step:?}");
        }
        let s = Scratch::new(&format!("apks-change-{case}-asking"));
        let result = import_with(
            &|code| {
                change(&s.0.join("apks"));
                play.plan(code)
            },
            &s.data(),
            &s.apks(),
            &install::free_space,
            LOCK_WAIT,
            &mut |_| {},
        );
        assert_changed(&result, &format!("{case} while asking"));
        assert_eq!(s.in_versions(), [""; 0], "{case} while asking");
    }
}

/// Writes over the signed split APK at `path`, without moving a byte, so that it holds the library [`EVIL`]. The file is
/// still a sound zip: only its signature tells.
fn change_in_place(path: &Path) {
    let split = |library| {
        unsigned_apk(
            &split_manifest(SPLIT, CODE),
            &[Entry::File(GAME_LIBRARY, library)],
        )
    };
    let (genuine, evil) = (split(LIBRARY), split(EVIL));
    assert_eq!(evil.len(), genuine.len());
    let end = genuine.len() - 22;
    let directory = u32::from_le_bytes(genuine[end + 16..end + 20].try_into().unwrap()) as usize;
    let file = File::options().write(true).open(path).unwrap();
    let block = file.metadata().unwrap().len() - genuine.len() as u64;
    file.write_all_at(&evil[..directory], 0).unwrap();
    file.write_all_at(&evil[directory..end], directory as u64 + block)
        .unwrap();
}

const EVIL: &[u8] = b"not a real_library";

/// The stamps of the files would give the change away too, but only once everything is extracted, and not on a volume
/// that lets a writer put them back.
#[test]
fn a_file_changed_in_place_after_the_check_is_not_extracted() {
    let s = Scratch::new("apks-in-place");
    let apks = s.apks();
    let mut signed: Vec<SignedApk> = apks
        .iter()
        .map(|path| SignedApk::open(File::open(path).unwrap(), &|_| true).unwrap())
        .collect();
    change_in_place(&apks[1]);
    let of_library = |folder: &Path| {
        let mut paths = walk(folder).into_iter();
        let library = paths.find(|path| path.ends_with(GAME_LIBRARY));
        library.map(|path| fs::read(path).unwrap())
    };
    let (unchecked, checked) = (s.0.join("unchecked"), s.0.join("checked"));
    extract_version(&apks, &unchecked, &Limits::default()).unwrap();
    assert_eq!(of_library(&unchecked).unwrap(), EVIL);
    fs::create_dir(&checked).unwrap();
    let result = extract_signed(&mut signed, &checked, &Limits::default());
    let result = result.map(|extracted| extracted.path.display().to_string());
    assert_changed(&result, "extraction");
    assert_eq!(of_library(&checked), None);

    let s = Scratch::new("apks-in-place-import");
    let apks = s.apks();
    let mut extracted = None;
    let result = Play::licensed().import_hooked(&s, &apks, LOCK_WAIT, &mut |step| match step {
        Step::Planned => change_in_place(&apks[1]),
        Step::AllCopied => extracted = Some(of_library(&s.versions())),
        _ => {}
    });
    assert_changed(&result, "import");
    assert_eq!(extracted, Some(None));
    assert_eq!(s.in_versions(), [""; 0]);
}

/// The files themselves are never touched and are back in the end, so nothing tells that others were in their place while
/// the import read them. It installs the ones it asked Google about, as those are the files it has open.
#[test]
fn files_put_in_the_place_of_the_checked_ones_meanwhile_are_not_what_is_installed() {
    let other_library = apk(
        &split_manifest(SPLIT, CODE),
        &[Entry::File(GAME_LIBRARY, b"not the same library")],
    );
    for (case, base, split) in [
        (
            "both",
            base_apk(OTHER_VERSION, OTHER_CODE),
            split_apk(OTHER_CODE),
        ),
        ("code", base_apk(VERSION, OTHER_CODE), split_apk(OTHER_CODE)),
        ("name", base_apk(OTHER_VERSION, CODE), split_apk(CODE)),
        ("library", base_apk(VERSION, CODE), other_library),
    ] {
        let s = Scratch::new(&format!("apks-swap-{case}"));
        let apks = s.apks();
        let (shown, hidden, aside) = (s.0.join("apks"), s.0.join("hidden"), s.0.join("aside"));
        write(&hidden.join("base.apk"), &base);
        write(&hidden.join("split.apk"), &split);
        let result = Play::licensed().import_hooked(&s, &apks, LOCK_WAIT, &mut |step| {
            let (from, to) = match step {
                Step::Planned => (&shown, &aside),
                Step::AllCopied => (&aside, &shown),
                _ => return,
            };
            if step == Step::AllCopied {
                fs::rename(&shown, &hidden).unwrap();
            }
            fs::rename(from, to).unwrap();
            if step == Step::Planned {
                fs::rename(&hidden, &shown).unwrap();
            }
        });
        assert_eq!(result.unwrap(), VERSION, "{case}");
        assert_eq!(s.in_versions(), [VERSION], "{case}");
        let installed = s.versions().join(VERSION);
        let library = fs::read(installed.join(GAME_LIBRARY)).unwrap();
        assert_eq!(library, LIBRARY, "{case}");
        let manifest = fs::read(installed.join(MANIFEST_ENTRY)).unwrap();
        assert_eq!(manifest, base_manifest(VERSION, CODE).to_axml(), "{case}");
    }
}

/// The rule Nasir set for APK files: the code in one that Minecraft's own key did not sign never runs.
#[test]
fn a_set_with_one_file_minecraft_did_not_sign_is_refused_before_google_is_asked() {
    let unsigned: [Vec<u8>; 3] = [
        unsigned_apk(
            &base_manifest(VERSION, CODE),
            &[Entry::File("assets/a.json", b"{}")],
        ),
        unsigned_apk(
            &split_manifest(SPLIT, CODE),
            &[Entry::File(GAME_LIBRARY, LIBRARY)],
        ),
        unsigned_apk(
            &split_manifest("install_pack", CODE),
            &[Entry::File("assets/pack.json", b"{}")],
        ),
    ];
    let genuine = unsigned.each_ref().map(|apk| trusted_signer().sign(apk));
    let stranger = Signer::new(KeyKind::P256);
    type Forge<'a> = &'a dyn Fn(&[u8]) -> Vec<u8>;
    let cases: [(Forge<'_>, &str); 4] = [
        (
            &|unsigned| unsigned.to_vec(),
            "it has no v2 or v3 signature",
        ),
        (
            &|unsigned| stranger.sign(unsigned),
            "it is signed with another certificate",
        ),
        (
            &|unsigned| stranger.sign_as(unsigned, Scheme::V3, stranger.algorithm()),
            "it is signed with another certificate",
        ),
        (
            &|unsigned| {
                let mut changed = trusted_signer().sign(unsigned);
                // The first entry's time, which leaves the manifest as it is.
                changed[10] ^= 1;
                changed
            },
            "it has changed since it was signed",
        ),
    ];
    let s = Scratch::new("apks-not-genuine");
    let mut play = Play::new();
    let silent = play.silent();
    for (forge, reason) in cases {
        for forged in 0..genuine.len() {
            let mut files = genuine.clone();
            files[forged] = forge(&unsigned[forged]);
            let apks = [0, 1, 2].map(|n| s.apk(&format!("{n}.apk"), &files[n]));
            let result = play.import(&s, &apks);
            assert!(
                matches!(&result, Err(ApkImportError::NotGenuine { apk, .. }) if *apk == forged),
                "{result:?}"
            );
            assert_eq!(
                message(result),
                format!(
                    "APK {} does not carry Minecraft's own signature, so bmac does not import it: {reason}",
                    forged + 1
                )
            );
            s.assert_nothing_written();
        }
    }
    silent.iter().for_each(Mock::assert);

    let apks = [0, 1, 2].map(|n| s.apk(&format!("{n}.apk"), &genuine[n]));
    assert_eq!(Play::licensed().import(&s, &apks).unwrap(), VERSION);
}

#[test]
fn a_disk_without_room_is_refused_before_a_file_is_written() {
    let s = Scratch::new("apks-space");
    let play = Play::licensed();
    // As the extraction counts it: the files it writes but the manifest.
    let bytes = (b"{}".len() + b"[]".len() + LIBRARY.len()) as u64;
    let import = |free: u64| {
        import_with(
            &|code| play.plan(code),
            &s.data(),
            &s.apks(),
            &|_| Ok(free),
            LOCK_WAIT,
            &mut |_| {},
        )
    };
    let full = import(bytes - 1).unwrap_err();
    assert!(
        matches!(&full, ApkImportError::Import(ImportError::Write(error)) if error.kind() == io::ErrorKind::StorageFull),
        "{full:?}"
    );
    assert_eq!(s.in_versions(), [""; 0]);
    assert_eq!(import(bytes).unwrap(), VERSION);
}

#[test]
fn a_game_over_the_default_limit_is_too_large_and_not_a_full_disk() {
    let limits = Limits::default();
    let error = ExtractError::TooLarge {
        limit: limits.max_total_bytes,
    };
    let error = ApkImportError::from_extraction(error, &limits);
    assert!(
        matches!(error, ApkImportError::Apks(ExtractError::TooLarge { .. })),
        "{error:?}"
    );
}

#[test]
fn a_versions_folder_that_cannot_be_written_to_is_a_write_error() {
    let s = Scratch::new("apks-unwritable");
    fs::create_dir_all(s.versions()).unwrap();
    fs::set_permissions(s.versions(), Permissions::from_mode(0o555)).unwrap();
    assert_eq!(
        message(Play::licensed().import(&s, &s.apks())),
        "could not write the game version folder: Permission denied (os error 13)"
    );
}

/// Runs itself again as a child process, which ends without any cleanup at a point its environment names.
#[test]
fn a_killed_import_leaves_no_version_and_the_next_one_cleans_up() {
    const CHILD: &str = "BMAC_APK_IMPORT_TEST_CHILD";
    const STEP: &str = "BMAC_APK_IMPORT_TEST_STEP";
    if let Some(root) = std::env::var_os(CHILD) {
        let root = PathBuf::from(root);
        let last = std::env::var(STEP).unwrap();
        let play = Play::licensed();
        let _ = import_with(
            &|code| play.plan(code),
            &root.join("data"),
            &["base.apk", "split.apk"].map(|name| root.join("apks").join(name)),
            &install::free_space,
            LOCK_WAIT,
            &mut |step| {
                if format!("{step:?}") == last {
                    let pid = rustix::process::getpid();
                    let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
                    // The signal can take a moment to end this thread.
                    thread::sleep(Duration::from_secs(60));
                }
            },
        );
        return;
    }
    for step in [Step::AllCopied, Step::Placing] {
        let s = Scratch::new(&format!("apks-killed-{step:?}"));
        let apks = s.apks();
        let before = state(&s.0.join("apks"));
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "version_import::tests::apks::a_killed_import_leaves_no_version_and_the_next_one_cleans_up",
            ])
            .env(CHILD, &s.0)
            .env(STEP, format!("{step:?}"))
            // The child's own trusted signer is another one.
            .env(TRUSTED_SIGNER_ENV, trusted_signer().fingerprint().to_string())
            .output()
            .unwrap()
            .status;
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&status),
            Some(9)
        );
        assert!(s.installed().is_empty());
        assert_eq!(s.in_versions().len(), 1);

        assert_eq!(Play::licensed().import(&s, &apks).unwrap(), VERSION);
        assert_eq!(s.in_versions(), [VERSION]);
        assert_eq!(state(&s.0.join("apks")), before);
    }
}

#[test]
fn of_two_imports_or_a_download_of_one_version_the_first_to_finish_is_kept() {
    for step in [Step::Planned, Step::Checked, Step::Placing] {
        let s = Scratch::new(&format!("apks-side-by-side-{step:?}"));
        let play = Play::licensed();
        let apks = s.apks();
        let library = s.versions().join(VERSION).join(GAME_LIBRARY);
        type Other<'a> = &'a dyn Fn();
        let import = || assert_eq!(play.import(&s, &apks).unwrap(), VERSION);
        let folder = || assert_eq!(s.import().unwrap(), VERSION);
        let download = || {
            extract::extract_version(&apks, &s.data(), &Limits::default()).unwrap();
        };
        let others: [(Other<'_>, &[u8]); 3] = [
            (&import, LIBRARY),
            (&folder, b"the game"),
            (&download, LIBRARY),
        ];
        for (other, kept) in others {
            let result = play.import_at(&s, &apks, step, other);
            assert!(
                matches!(
                    result,
                    Err(ApkImportError::Import(ImportError::AlreadyInstalled { .. }))
                ),
                "{step:?}: {result:?}"
            );
            assert_eq!(s.in_versions(), [VERSION]);
            assert_eq!(fs::read(&library).unwrap(), kept);
            installed::delete(&s.data(), VERSION).unwrap();
        }
    }
}

#[test]
fn a_delete_beside_an_import_disturbs_neither_and_a_held_lock_ends_the_wait() {
    let s = Scratch::new("apks-beside-delete");
    let play = Play::licensed();
    let apks = s.apks();
    fill(&s.versions().join("1.0"), &manifest(GAME, "1.0"));
    let result = play.import_at(&s, &apks, Step::AllCopied, || {
        installed::delete(&s.data(), "1.0").unwrap();
    });
    assert_eq!(result.unwrap(), VERSION);
    assert_eq!(s.in_versions(), [VERSION]);

    fs::remove_file(s.versions().join(VERSION).join(GAME_LIBRARY)).unwrap();
    let versions = s.versions();
    let _held = VersionsLock::take_until(&versions, || false).unwrap();
    let result = play.import_hooked(&s, &apks, Duration::ZERO, &mut |_| {});
    assert!(
        matches!(result, Err(ApkImportError::Import(ImportError::InUse))),
        "{result:?}"
    );
    assert_eq!(s.in_versions(), [VERSION]);
}
