//! [`KeychainStore`]'s single-item logic, against a fake keychain. Nothing here reaches the real one.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

use super::encoding::{self, FORMAT_TAG, Values};
use super::item::Items;
use super::tests::{FAKE, assert_hides_fake};
use super::*;

/// Generic-password items under one service, by account name.
#[derive(Default)]
struct FakeKeychain {
    items: Mutex<BTreeMap<String, Vec<u8>>>,
    reads: AtomicUsize,
    /// Keeps each read waiting, so that two threads that read without a lock both see the same data.
    slow_reads: bool,
    /// Removing the item with this account fails.
    failing_remove: Option<&'static str>,
}

impl FakeKeychain {
    fn holding(items: &[(&str, &[u8])]) -> Arc<Self> {
        let fake = Self::default();
        for (account, data) in items {
            fake.items().insert((*account).to_owned(), data.to_vec());
        }
        Arc::new(fake)
    }

    fn items(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Vec<u8>>> {
        self.items.lock().unwrap()
    }

    fn accounts(&self) -> Vec<String> {
        self.items().keys().cloned().collect()
    }

    fn store(self: &Arc<Self>) -> KeychainStore {
        KeychainStore::with_items(Box::new(Arc::clone(self)))
    }
}

impl Items for Arc<FakeKeychain> {
    fn read(&self, account: &str) -> Result<Option<Vec<u8>>, Error> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let data = self.items().get(account).cloned();
        if self.slow_reads {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(data)
    }

    fn write(&self, account: &str, data: &[u8]) -> Result<(), Error> {
        self.items().insert(account.to_owned(), data.to_vec());
        Ok(())
    }

    fn remove(&self, account: &str) -> Result<bool, Error> {
        if self.failing_remove == Some(account) {
            return Err(denied());
        }
        Ok(self.items().remove(account).is_some())
    }
}

fn denied() -> Error {
    Error::Keychain {
        code: -25293,
        message: "denied".into(),
    }
}

fn tagged(lines: &str) -> Vec<u8> {
    format!("{FORMAT_TAG}\n{lines}").into_bytes()
}

/// A value for every key, with `=`, an empty value and non-ASCII text among them.
fn every_value() -> Values {
    let mut values: Values = Key::ALL
        .into_iter()
        .map(|key| (key, Secret::new(format!("{FAKE}-{}", key.name()))))
        .collect();
    values.insert(Key::AccountToken, Secret::new("oauth2_4/a=b=="));
    values.insert(Key::Email, Secret::new("plàyer@example.test"));
    values.insert(Key::Profile, Secret::new(""));
    values
}

#[test]
fn the_item_account_is_fixed_and_no_older_item_uses_it() {
    assert_eq!(ITEM_ACCOUNT, "account");
    assert!(Key::ALL.iter().all(|key| key.name() != ITEM_ACCOUNT));
}

#[test]
fn encoding_is_a_tag_line_then_one_line_per_key() {
    let values = Values::from([
        (Key::Email, Secret::new("player@example.test")),
        (Key::AccountToken, Secret::new("a=b")),
    ]);
    let text = "bmac-google-items 1\naccount_token=a=b\nemail=player@example.test\n";
    assert_eq!(encoding::encode(&values), Ok(text.as_bytes().to_vec()));
}

#[test]
fn encoding_round_trips_every_key() {
    let values = every_value();
    assert_eq!(values.len(), Key::ALL.len());
    let data = encoding::encode(&values).unwrap();
    assert_eq!(encoding::decode(&data), Ok(values));
    assert_eq!(encoding::decode(&tagged("")), Ok(Values::new()));
}

#[test]
fn values_with_a_line_break_are_refused_before_the_keychain_is_read() {
    let fake = FakeKeychain::holding(&[(ITEM_ACCOUNT, &tagged("email=kept\n"))]);
    let store = fake.store();
    for value in [format!("{FAKE}\nemail=x"), format!("{FAKE}\r")] {
        let value = Secret::new(value);
        let refused = Err(Error::LineBreak(Key::TocCookie));
        assert_eq!(store.set(Key::TocCookie, &value), refused);
        let values = Values::from([(Key::TocCookie, value)]);
        assert_eq!(encoding::encode(&values), refused.map(|()| Vec::new()));
    }
    assert_eq!(fake.reads.load(Ordering::SeqCst), 0);
    assert_eq!(fake.items()[ITEM_ACCOUNT], tagged("email=kept\n"));
    assert_hides_fake(&Error::LineBreak(Key::TocCookie).to_string());
}

#[test]
fn an_item_that_does_not_parse_is_an_error() {
    let cases: [(Vec<u8>, Corrupt); 12] = [
        (Vec::new(), Corrupt::NoFormatTag),
        (b"\xff\n".to_vec(), Corrupt::NotUtf8),
        (b"bmac-google-items 2\n".to_vec(), Corrupt::NoFormatTag),
        (b"email=x\n".to_vec(), Corrupt::NoFormatTag),
        (
            format!("{FORMAT_TAG}\r\n").into_bytes(),
            Corrupt::NoFormatTag,
        ),
        (tagged("email=x"), Corrupt::NoFinalNewline),
        (tagged("email=x\n\n"), Corrupt::NoEquals { line: 3 }),
        (tagged("email\n"), Corrupt::NoEquals { line: 2 }),
        (tagged("Email=x\n"), Corrupt::UnknownKey { line: 2 }),
        (tagged("email=a\nemail=b\n"), Corrupt::Repeated(Key::Email)),
        (
            tagged("email=x\ntoc_cookie=a\rb\n"),
            Corrupt::CarriageReturn { line: 3 },
        ),
        (tagged("email=x\r\n"), Corrupt::CarriageReturn { line: 2 }),
    ];
    for (data, problem) in cases {
        let corrupt = Err(Error::Corrupt(problem));
        assert_eq!(
            encoding::decode(&data),
            corrupt.clone().map(|()| Values::new())
        );
        let fake = FakeKeychain::holding(&[(ITEM_ACCOUNT, &data)]);
        let store = fake.store();
        assert_eq!(store.get(Key::Email), corrupt.clone().map(|()| None));
        assert_eq!(signed_in(&store), corrupt.clone().map(|()| false));
        assert_eq!(store.set(Key::Email, &Secret::new("y")), corrupt.clone());
        assert_eq!(store.delete(Key::Email), corrupt.map(|()| false));
        assert_eq!(fake.items()[ITEM_ACCOUNT], data, "{problem}");
    }
}

#[test]
fn a_corrupt_item_error_quotes_no_value() {
    for lines in [format!("{FAKE}\n"), format!("{FAKE}={FAKE}\n")] {
        let error = encoding::decode(&tagged(&lines)).unwrap_err();
        assert_hides_fake(&error.to_string());
        assert_hides_fake(&format!("{error:?}"));
    }
}

#[test]
fn every_value_lives_in_the_one_item() {
    let fake = FakeKeychain::holding(&[]);
    let store = fake.store();
    for (key, value) in every_value() {
        store.set(key, &value).unwrap();
    }
    assert_eq!(fake.accounts(), [ITEM_ACCOUNT]);
    for (key, value) in every_value() {
        assert_eq!(store.get(key), Ok(Some(value)), "{}", key.name());
    }
    let data = fake.items()[ITEM_ACCOUNT].clone();
    assert_eq!(encoding::decode(&data), Ok(every_value()));
    assert_hides_fake(&format!("{store:?}"));
}

#[test]
fn deleting_the_last_value_removes_the_item() {
    let fake = FakeKeychain::holding(&[]);
    let store = fake.store();
    store.set(Key::AccountToken, &Secret::new(FAKE)).unwrap();
    store
        .set(Key::Email, &Secret::new("player@example.test"))
        .unwrap();
    assert_eq!(store.delete(Key::AccountToken), Ok(true));
    assert_eq!(fake.accounts(), [ITEM_ACCOUNT]);
    assert_eq!(store.delete(Key::AccountToken), Ok(false));
    assert_eq!(store.delete(Key::Email), Ok(true));
    assert!(fake.accounts().is_empty());
    assert_eq!(store.delete(Key::Email), Ok(false));
    assert!(fake.accounts().is_empty());
}

#[test]
fn concurrent_sets_from_two_threads_both_survive() {
    let fake = Arc::new(FakeKeychain {
        slow_reads: true,
        ..FakeKeychain::default()
    });
    let start = Arc::new(Barrier::new(2));
    let (first, second) = Key::ALL.split_at(Key::ALL.len() / 2);
    let threads: Vec<_> = [first.to_vec(), second.to_vec()]
        .into_iter()
        .map(|keys| {
            // A store of its own, as the CLI and the app each open one, so that only a lock shared by every
            // store keeps the two threads apart.
            let (store, start) = (fake.store(), Arc::clone(&start));
            std::thread::spawn(move || {
                start.wait();
                for key in keys {
                    store.set(key, &Secret::new(key.name())).unwrap();
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let store = fake.store();
    for key in Key::ALL {
        assert_eq!(
            store.get(key),
            Ok(Some(Secret::new(key.name()))),
            "{}",
            key.name()
        );
    }
}

#[test]
fn legacy_per_key_items_are_never_read() {
    let fake = FakeKeychain::holding(&[("account_token", FAKE.as_bytes()), ("email", b"x")]);
    let store = fake.store();
    assert_eq!(signed_in(&store), Ok(false));
    assert_eq!(store.get(Key::Email), Ok(None));
}

#[test]
fn sign_out_removes_the_item_and_legacy_items_and_counts_them() {
    let fake = FakeKeychain::holding(&[
        (ITEM_ACCOUNT, &tagged("email=x\n")),
        ("account_token", FAKE.as_bytes()),
        ("toc_cookie", FAKE.as_bytes()),
        ("not_bmac", b"x"),
    ]);
    let store = fake.store();
    assert_eq!(sign_out(&store), Ok(3));
    assert_eq!(fake.accounts(), ["not_bmac"]);
    assert_eq!(sign_out(&store), Ok(0));
}

#[test]
fn sign_out_removes_a_corrupt_item() {
    let fake = FakeKeychain::holding(&[(ITEM_ACCOUNT, b"garbage")]);
    assert_eq!(sign_out(&fake.store()), Ok(1));
    assert!(fake.accounts().is_empty());
}

#[test]
fn sign_out_names_each_item_it_could_not_delete_and_deletes_the_rest() {
    let fake = Arc::new(FakeKeychain {
        failing_remove: Some("email"),
        ..FakeKeychain::default()
    });
    for account in [ITEM_ACCOUNT, "email", "profile"] {
        fake.items().insert(account.to_owned(), tagged(""));
    }
    let result = sign_out(&fake.store());
    let failed = vec![("email", denied())];
    assert_eq!(result, Err(Error::SignOut { deleted: 2, failed }));
    assert_eq!(fake.accounts(), ["email"]);
}

#[test]
fn sign_out_calls_the_one_item_the_bmac_item_when_it_cannot_be_deleted() {
    let fake = Arc::new(FakeKeychain {
        failing_remove: Some(ITEM_ACCOUNT),
        ..FakeKeychain::default()
    });
    fake.items().insert(ITEM_ACCOUNT.to_owned(), tagged(""));
    let error = sign_out(&fake.store()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "signed out partly: deleted 0 items; could not delete the bmac item (Keychain error -25293: denied)"
    );
}
