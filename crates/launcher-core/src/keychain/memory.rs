use std::collections::HashMap;
use std::sync::Mutex;

use super::{Error, Key, Secret, TokenStore};

/// A store that lives as long as the value. For tests and `BMAC_TOKEN_STORE=memory`.
#[derive(Debug, Default)]
pub struct MemoryStore {
    items: Mutex<HashMap<Key, Secret>>,
}

impl MemoryStore {
    fn items(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Secret>> {
        // A panic while the lock was held cannot leave the map half-written, so the data is still usable.
        self.items
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl TokenStore for MemoryStore {
    fn get(&self, key: Key) -> Result<Option<Secret>, Error> {
        Ok(self.items().get(&key).cloned())
    }

    fn set(&self, key: Key, value: &Secret) -> Result<(), Error> {
        self.items().insert(key, value.clone());
        Ok(())
    }

    fn delete(&self, key: Key) -> Result<bool, Error> {
        Ok(self.items().remove(&key).is_some())
    }
}
