use std::fmt;
use std::sync::{Mutex, MutexGuard};

use super::encoding::{self, Values};
use super::macos::LoginKeychain;
use super::{Error, Key, SERVICE, Secret, TokenStore, delete_each};

/// The account name of the one item that holds every value.
pub const ITEM_ACCOUNT: &str = "account";

/// How a sign-out error names the one item; "account" alone would read as the Google account.
const ITEM_LABEL: &str = "the bmac item";

/// Held across each read, change and write of the item, so two threads cannot lose each other's change. One lock
/// for the process, not per store, because every store opens the same item. Reads take it too, so that a thread
/// waiting on a Keychain prompt keeps the others from raising a second one.
static ITEM_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    // The lock guards no data of its own, so a panic while it was held leaves nothing half-written.
    ITEM_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Raw generic-password items under one service, by account name.
pub(super) trait Items: Send + Sync {
    fn read(&self, account: &str) -> Result<Option<Vec<u8>>, Error>;
    /// Creates the item or replaces its data.
    fn write(&self, account: &str, data: &[u8]) -> Result<(), Error>;
    /// Returns whether there was an item to delete.
    fn remove(&self, account: &str) -> Result<bool, Error>;
}

/// Every value in one generic-password item: service [`SERVICE`], account [`ITEM_ACCOUNT`], data in the format of
/// `encoding.rs`. macOS then asks an untrusted build for access once, not once per value.
pub struct KeychainStore {
    items: Box<dyn Items>,
}

impl KeychainStore {
    pub fn google() -> Self {
        Self::with_items(Box::new(LoginKeychain::new(SERVICE)))
    }

    #[cfg(test)]
    pub(super) fn for_service(service: &'static str) -> Self {
        Self::with_items(Box::new(LoginKeychain::new(service)))
    }

    pub(super) fn with_items(items: Box<dyn Items>) -> Self {
        Self { items }
    }

    fn load(&self) -> Result<Values, Error> {
        match self.items.read(ITEM_ACCOUNT)? {
            Some(data) => encoding::decode(&data),
            None => Ok(Values::new()),
        }
    }

    /// Writes `values`, or removes the item when there are none.
    fn save(&self, values: &Values) -> Result<(), Error> {
        if values.is_empty() {
            self.items.remove(ITEM_ACCOUNT).map(drop)
        } else {
            self.items.write(ITEM_ACCOUNT, &encoding::encode(values)?)
        }
    }
}

impl fmt::Debug for KeychainStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeychainStore")
            .field("account", &ITEM_ACCOUNT)
            .finish_non_exhaustive()
    }
}

impl TokenStore for KeychainStore {
    fn get(&self, key: Key) -> Result<Option<Secret>, Error> {
        let _lock = lock();
        Ok(self.load()?.remove(&key))
    }

    fn set(&self, key: Key, value: &Secret) -> Result<(), Error> {
        encoding::check(key, value)?;
        let _lock = lock();
        let mut values = self.load()?;
        values.insert(key, value.clone());
        self.save(&values)
    }

    fn delete(&self, key: Key) -> Result<bool, Error> {
        let _lock = lock();
        let mut values = self.load()?;
        let existed = values.remove(&key).is_some();
        if existed {
            self.save(&values)?;
        }
        Ok(existed)
    }

    /// Removes the item, unread so that a corrupt one goes too, and every per-key item that builds before T-028 made
    /// under the same service. Those are never read; their owner signs in again. Counts Keychain items, not values.
    fn delete_all(&self) -> Result<usize, Error> {
        let _lock = lock();
        let mut accounts = vec![ITEM_ACCOUNT];
        accounts.extend(Key::ALL.map(Key::name));
        delete_each(
            &accounts,
            |account| {
                if account == ITEM_ACCOUNT {
                    ITEM_LABEL
                } else {
                    account
                }
            },
            |account| self.items.remove(account),
        )
    }
}
