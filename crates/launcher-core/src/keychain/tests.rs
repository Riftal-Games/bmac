use std::marker::PhantomData;

use super::*;

// Fake, and chosen so that no three-character run of it occurs in "Secret(<redacted>)".
pub(super) const FAKE: &str = "QZXJ-fake-0451";

pub(super) fn assert_hides_fake(text: &str) {
    let chars: Vec<char> = FAKE.chars().collect();
    for part in chars.windows(3) {
        let part: String = part.iter().collect();
        assert!(!text.contains(&part), "{text:?} contains {part:?}");
    }
}

#[test]
fn display_and_debug_show_no_part_of_the_value() {
    let secret = Secret::new(FAKE);
    for text in [
        format!("{secret}"),
        format!("{secret:?}"),
        format!("{secret:#?}"),
        format!("{:?}", Some(&secret)),
    ] {
        assert_hides_fake(&text);
    }
}

#[test]
fn stores_print_no_value() {
    let store = MemoryStore::default();
    store.set(Key::AccountToken, &Secret::new(FAKE)).unwrap();
    assert_hides_fake(&format!("{store:?}"));
}

// The inherent const exists only when `T: Serialize`; otherwise the blanket trait's const answers.
struct Probe<T>(PhantomData<T>);
trait NotSerialize {
    const SERIALIZE: bool = false;
}
impl<T> NotSerialize for Probe<T> {}
impl<T: serde::Serialize> Probe<T> {
    const SERIALIZE: bool = true;
}

#[test]
fn secret_has_no_serialize_impl() {
    // String shows that the probe does detect a Serialize impl.
    let serialize = [Probe::<String>::SERIALIZE, Probe::<Secret>::SERIALIZE];
    assert_eq!(serialize, [true, false]);
}

#[test]
fn expose_returns_the_value() {
    assert_eq!(Secret::new(FAKE).expose(), FAKE);
}

#[test]
fn item_names_follow_adr_006() {
    assert_eq!(SERVICE, "games.riftal.bmac.google");
    let names: Vec<_> = Key::ALL.iter().map(|key| key.name()).collect();
    assert_eq!(
        names,
        [
            "account_token",
            "email",
            "android_id",
            "security_token",
            "checkin_consistency_token",
            "checkin_time_ms",
            "profile",
            "device_config_token",
            "toc_cookie",
            "accepted_terms",
        ]
    );
}

#[test]
fn play_tokens_belong_to_the_check_in_and_go_with_it() {
    for key in [Key::DeviceConfigToken, Key::TocCookie, Key::AcceptedTerms] {
        assert!(Key::CHECKIN.contains(&key), "{}", key.name());
        assert!(Key::ALL.contains(&key), "{}", key.name());
    }
    assert!(Key::CHECKIN.iter().all(|key| Key::ALL.contains(key)));
}

#[test]
fn memory_store_sets_replaces_and_deletes() {
    let store = MemoryStore::default();
    assert_eq!(store.get(Key::AccountToken), Ok(None));
    store.set(Key::AccountToken, &Secret::new("one")).unwrap();
    store.set(Key::AccountToken, &Secret::new(FAKE)).unwrap();
    assert_eq!(store.get(Key::AccountToken), Ok(Some(Secret::new(FAKE))));
    assert_eq!(store.delete(Key::AccountToken), Ok(true));
    assert_eq!(store.delete(Key::AccountToken), Ok(false));
    assert_eq!(store.get(Key::AccountToken), Ok(None));
}

#[test]
fn signed_in_follows_the_account_token() {
    let store = MemoryStore::default();
    assert_eq!(signed_in(&store), Ok(false));
    store.set(Key::AccountToken, &Secret::new(FAKE)).unwrap();
    assert_eq!(signed_in(&store), Ok(true));
}

#[test]
fn sign_out_deletes_every_item_and_counts_them() {
    let store = MemoryStore::default();
    for key in Key::ALL {
        store.set(key, &Secret::new(FAKE)).unwrap();
    }
    assert_eq!(sign_out(&store), Ok(Key::ALL.len()));
    assert_eq!(signed_in(&store), Ok(false));
    assert_eq!(sign_out(&store), Ok(0));
}

struct BrokenStore;

impl TokenStore for BrokenStore {
    fn get(&self, _: Key) -> Result<Option<Secret>, Error> {
        Err(Error::Keychain {
            code: -25293,
            message: "denied".into(),
        })
    }
    fn set(&self, _: Key, _: &Secret) -> Result<(), Error> {
        self.get(Key::AccountToken).map(drop)
    }
    fn delete(&self, _: Key) -> Result<bool, Error> {
        self.get(Key::AccountToken).map(|_| false)
    }
}

#[test]
fn keychain_failures_are_errors_not_signed_out() {
    let expected = Err(Error::Keychain {
        code: -25293,
        message: "denied".into(),
    });
    assert_eq!(signed_in(&BrokenStore), expected.map(|()| false));
}

#[test]
fn sign_out_reports_every_key_it_could_not_delete() {
    let Error::SignOut { deleted, failed } = sign_out(&BrokenStore).unwrap_err() else {
        panic!("not a sign-out error");
    };
    assert_eq!(deleted, 0);
    let names: Vec<_> = failed.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, Key::ALL.map(Key::name));
    assert_eq!(
        Error::SignOut {
            deleted,
            failed: failed[..1].to_vec(),
        }
        .to_string(),
        "signed out partly: deleted 0 items; could not delete account_token (Keychain error -25293: denied)"
    );
}

#[test]
fn a_failed_delete_does_not_stop_the_others() {
    let denied = Error::Keychain {
        code: -25293,
        message: "denied".into(),
    };
    let mut tried = Vec::new();
    let result = delete_each(
        &["first", "middle", "last"],
        |key| key,
        |key| {
            tried.push(key);
            match key {
                "middle" => Err(denied.clone()),
                _ => Ok(true),
            }
        },
    );
    assert_eq!(tried, ["first", "middle", "last"]);
    assert_eq!(
        result,
        Err(Error::SignOut {
            deleted: 2,
            failed: vec![("middle", denied)],
        })
    );
}

#[test]
fn delete_each_counts_only_items_that_existed() {
    let result = delete_each(&["a", "b", "c"], |key| key, |key| Ok(key != "b"));
    assert_eq!(result, Ok(2));
}

#[test]
fn selection_defaults_to_the_keychain() {
    for choice in [None, Some("")] {
        assert_eq!(Backend::select(choice, true), Ok(Backend::Keychain));
    }
}

#[test]
fn memory_is_selected_when_overrides_are_allowed() {
    assert_eq!(Backend::select(Some("memory"), true), Ok(Backend::Memory));
}

#[test]
fn unknown_store_is_an_error_when_overrides_are_allowed() {
    let error = Backend::select(Some("Memory"), true).unwrap_err();
    assert_eq!(error, Error::UnknownStore);
    assert_eq!(
        error.to_string(),
        "BMAC_TOKEN_STORE must be \"memory\" or unset"
    );
}

#[test]
fn release_style_config_ignores_the_store_override() {
    for choice in [Some("memory"), Some("bogus")] {
        assert_eq!(Backend::select(choice, false), Ok(Backend::Keychain));
    }
}

#[test]
fn overrides_are_allowed_exactly_in_debug_builds() {
    assert_eq!(ALLOW_OVERRIDES, cfg!(debug_assertions));
}

// The gate runs debug tests only; `cargo test --release` also exercises the real release wiring.
#[cfg(not(debug_assertions))]
#[test]
fn release_build_ignores_memory_override() {
    assert_eq!(
        Backend::select(Some("memory"), ALLOW_OVERRIDES),
        Ok(Backend::Keychain)
    );
}

/// A service no real bmac item uses, so the ignored test cannot read or delete one.
const TEST_SERVICE: &str = "games.riftal.bmac.test";

/// Deletes the test item even when an assertion fails.
struct DeleteOnDrop<'a>(&'a KeychainStore);

impl Drop for DeleteOnDrop<'_> {
    fn drop(&mut self) {
        let _ = self.0.delete(Key::AccountToken);
    }
}

#[test]
#[ignore = "writes to the login keychain; run by hand on a Mac, never in CI"]
fn keychain_store_writes_reads_and_deletes_a_test_item() {
    let store = KeychainStore::for_service(TEST_SERVICE);
    let _cleanup = DeleteOnDrop(&store);
    assert_eq!(store.get(Key::AccountToken), Ok(None), "stale test item");
    store.set(Key::AccountToken, &Secret::new("one")).unwrap();
    store.set(Key::AccountToken, &Secret::new(FAKE)).unwrap();
    assert_eq!(store.get(Key::AccountToken), Ok(Some(Secret::new(FAKE))));
    assert_eq!(signed_in(&store), Ok(true));
    assert_eq!(sign_out(&store), Ok(1));
    assert_eq!(store.get(Key::AccountToken), Ok(None));
    assert_eq!(store.delete(Key::AccountToken), Ok(false));
}
