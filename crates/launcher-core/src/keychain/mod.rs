//! The token store: bmac's Google account items, kept only in the macOS login keychain (ADR-006 decision 10).
//!
//! Logic takes a [`TokenStore`], so tests run against [`MemoryStore`] and never touch a keychain.
//! `BMAC_TOKEN_STORE=memory` selects the in-memory store in debug builds only; a release build always uses
//! the Keychain, whatever its environment says.

mod macos;
mod memory;
mod redacted;
#[cfg(test)]
mod tests;

use std::fmt;

pub use macos::KeychainStore;
pub use memory::MemoryStore;
pub use redacted::Secret;

/// The Keychain service every bmac Google item is stored under: the app identifier plus `.google`.
pub const SERVICE: &str = "games.riftal.bmac.google";

/// Debug builds only: `memory` selects [`MemoryStore`] instead of the Keychain.
pub const STORE_ENV: &str = "BMAC_TOKEN_STORE";

/// Release builds ignore `BMAC_TOKEN_STORE`, so a release build cannot be pointed away from the Keychain.
const ALLOW_OVERRIDES: bool = cfg!(debug_assertions);

/// One item in the store. Its Keychain account name is [`Key::name`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// The long-lived Google account token. Secret.
    AccountToken,
    /// The account's e-mail. Personal data.
    Email,
    /// The android id check-in returned, in hex. Tied to the account.
    AndroidId,
    /// The security token check-in returned, in hex. Secret.
    SecurityToken,
    /// `deviceDataVersionInfo` from check-in. Secret.
    CheckinConsistencyToken,
    /// Google's time of the last check-in, in milliseconds.
    CheckinTimeMs,
    /// The device profile version the stored check-in was made with.
    Profile,
    /// `uploadDeviceConfigToken` from Play's `uploadDeviceConfig`. Secret.
    DeviceConfigToken,
    /// `cookie` from Play's `toc`. Secret.
    TocCookie,
    /// SHA-256, in lowercase hex, of the raw Play terms the user accepted. Not a secret; kept with the account's
    /// other items so that sign-out and a fresh check-in drop it.
    AcceptedTerms,
}

impl Key {
    /// Every item bmac stores; sign-out deletes exactly these.
    pub const ALL: [Key; 10] = [
        Key::AccountToken,
        Key::Email,
        Key::AndroidId,
        Key::SecurityToken,
        Key::CheckinConsistencyToken,
        Key::CheckinTimeMs,
        Key::Profile,
        Key::DeviceConfigToken,
        Key::TocCookie,
        Key::AcceptedTerms,
    ];

    /// What a check-in stores, the Play tokens issued for its android id, and the terms accepted for it. All belong
    /// to the account the check-in was made for.
    pub const CHECKIN: [Key; 8] = [
        Key::AndroidId,
        Key::SecurityToken,
        Key::CheckinConsistencyToken,
        Key::CheckinTimeMs,
        Key::Profile,
        Key::DeviceConfigToken,
        Key::TocCookie,
        Key::AcceptedTerms,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Key::AccountToken => "account_token",
            Key::Email => "email",
            Key::AndroidId => "android_id",
            Key::SecurityToken => "security_token",
            Key::CheckinConsistencyToken => "checkin_consistency_token",
            Key::CheckinTimeMs => "checkin_time_ms",
            Key::Profile => "profile",
            Key::DeviceConfigToken => "device_config_token",
            Key::TocCookie => "toc_cookie",
            Key::AcceptedTerms => "accepted_terms",
        }
    }
}

/// Never carries an item's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A Keychain call failed with this `OSStatus`.
    Keychain { code: i32, message: String },
    /// The item exists but its value is not UTF-8.
    NotUtf8(Key),
    /// `BMAC_TOKEN_STORE` holds something other than `memory`.
    UnknownStore,
    /// Sign-out deleted `deleted` items but could not delete these, named by key.
    SignOut {
        deleted: usize,
        failed: Vec<(&'static str, Error)>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Keychain { code, message } => write!(f, "Keychain error {code}: {message}"),
            Error::NotUtf8(key) => write!(f, "Keychain item {} is not UTF-8", key.name()),
            Error::UnknownStore => write!(f, "{STORE_ENV} must be \"memory\" or unset"),
            Error::SignOut { deleted, failed } => {
                write!(
                    f,
                    "signed out partly: deleted {deleted} items; could not delete "
                )?;
                for (index, (name, error)) in failed.iter().enumerate() {
                    let separator = if index == 0 { "" } else { ", " };
                    write!(f, "{separator}{name} ({error})")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {}

pub trait TokenStore {
    fn get(&self, key: Key) -> Result<Option<Secret>, Error>;
    /// Creates the item or replaces its value.
    fn set(&self, key: Key, value: &Secret) -> Result<(), Error>;
    /// Returns whether there was an item to delete.
    fn delete(&self, key: Key) -> Result<bool, Error>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Keychain,
    Memory,
}

impl Backend {
    /// The Keychain, or in debug builds the store `BMAC_TOKEN_STORE` names.
    pub fn from_env() -> Result<Self, Error> {
        Self::select(std::env::var(STORE_ENV).ok().as_deref(), ALLOW_OVERRIDES)
    }

    /// Takes `allow_overrides` as a value so that debug-build tests, the ones the gate runs, can check the
    /// release behaviour too.
    fn select(choice: Option<&str>, allow_overrides: bool) -> Result<Self, Error> {
        match choice {
            _ if !allow_overrides => Ok(Backend::Keychain),
            None | Some("") => Ok(Backend::Keychain),
            Some("memory") => Ok(Backend::Memory),
            Some(_) => Err(Error::UnknownStore),
        }
    }

    pub fn open(self) -> Box<dyn TokenStore> {
        match self {
            Backend::Keychain => Box::new(KeychainStore::google()),
            Backend::Memory => Box::new(MemoryStore::default()),
        }
    }
}

/// Whether a Google account token is stored. Reads the token but never returns it.
pub fn signed_in(store: &dyn TokenStore) -> Result<bool, Error> {
    Ok(store.get(Key::AccountToken)?.is_some())
}

/// Deletes every item in [`Key::ALL`] and returns how many existed. A failed delete does not stop the others;
/// the error then names each key that failed. Nothing outside bmac's service is touched.
pub fn sign_out(store: &dyn TokenStore) -> Result<usize, Error> {
    delete_each(&Key::ALL, Key::name, |key| store.delete(key))
}

/// Generic over the key so tests can cover a failure in the middle of a list longer than [`Key::ALL`].
fn delete_each<K: Copy>(
    keys: &[K],
    name: impl Fn(K) -> &'static str,
    mut delete: impl FnMut(K) -> Result<bool, Error>,
) -> Result<usize, Error> {
    let mut deleted = 0;
    let mut failed = Vec::new();
    for &key in keys {
        match delete(key) {
            Ok(existed) => deleted += usize::from(existed),
            Err(error) => failed.push((name(key), error)),
        }
    }
    if failed.is_empty() {
        Ok(deleted)
    } else {
        Err(Error::SignOut { deleted, failed })
    }
}
