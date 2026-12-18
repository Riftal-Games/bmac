//! The token store: bmac's Google account values, kept only in the macOS login keychain, all in one item
//! (ADR-006 decision 10).
//!
//! Logic takes a [`TokenStore`], so tests run against [`MemoryStore`] and never touch a keychain.
//! `BMAC_TOKEN_STORE=memory` selects the in-memory store in debug builds only; a release build always uses
//! the Keychain, whatever its environment says.

mod encoding;
mod item;
#[cfg(test)]
mod item_tests;
mod macos;
mod memory;
mod redacted;
#[cfg(test)]
mod tests;

use std::fmt;

pub use item::{ITEM_ACCOUNT, KeychainStore};
pub use memory::MemoryStore;
pub use redacted::Secret;

/// The Keychain service every bmac Google item is stored under: the app identifier plus `.google`.
pub const SERVICE: &str = "games.riftal.bmac.google";

/// Debug builds only: `memory` selects [`MemoryStore`] instead of the Keychain.
pub const STORE_ENV: &str = "BMAC_TOKEN_STORE";

/// Release builds ignore `BMAC_TOKEN_STORE`, so a release build cannot be pointed away from the Keychain.
const ALLOW_OVERRIDES: bool = cfg!(debug_assertions);

/// One value in the store, named [`Key::name`] inside the Keychain item. Builds before T-028 kept each value in its
/// own item, with the name as the account; sign-out still deletes those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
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
    /// Every value bmac stores; sign-out deletes exactly these.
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
    /// The Keychain item is not in the format bmac writes.
    Corrupt(Corrupt),
    /// The value for this key holds a line break, which the item's format cannot carry.
    LineBreak(Key),
    /// `BMAC_TOKEN_STORE` holds something other than `memory`.
    UnknownStore,
    /// Sign-out deleted `deleted` items but could not delete these: the one item as "the bmac item", a per-key
    /// item (or a [`MemoryStore`] value) by its key name.
    SignOut {
        deleted: usize,
        failed: Vec<(&'static str, Error)>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Keychain { code, message } => write!(f, "Keychain error {code}: {message}"),
            Error::Corrupt(problem) => write!(f, "bmac's Keychain item is unreadable: {problem}"),
            Error::LineBreak(key) => write!(
                f,
                "the value for {} holds a line break, which bmac does not store",
                key.name()
            ),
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

/// Why the Keychain item could not be read. Names a key or a line number, never a line's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corrupt {
    NotUtf8,
    /// The first line is not the format tag bmac writes.
    NoFormatTag,
    NoFinalNewline,
    NoEquals {
        line: usize,
    },
    UnknownKey {
        line: usize,
    },
    Repeated(Key),
    /// bmac never stores a value with a line break, so a `\r` means bmac did not write the item.
    CarriageReturn {
        line: usize,
    },
}

impl fmt::Display for Corrupt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Corrupt::NotUtf8 => f.write_str("not UTF-8"),
            Corrupt::NoFormatTag => f.write_str("no known format tag"),
            Corrupt::NoFinalNewline => f.write_str("no final line break"),
            Corrupt::NoEquals { line } => write!(f, "line {line} has no '='"),
            Corrupt::UnknownKey { line } => write!(f, "line {line} names no known key"),
            Corrupt::Repeated(key) => write!(f, "{} appears twice", key.name()),
            Corrupt::CarriageReturn { line } => write!(f, "line {line} holds a carriage return"),
        }
    }
}

pub trait TokenStore {
    fn get(&self, key: Key) -> Result<Option<Secret>, Error>;
    /// Stores `value` for `key`, replacing any earlier value.
    fn set(&self, key: Key, value: &Secret) -> Result<(), Error>;
    /// Returns whether there was a value to delete.
    fn delete(&self, key: Key) -> Result<bool, Error>;
    /// Deletes everything the store keeps for the account and returns how many stored items existed.
    fn delete_all(&self) -> Result<usize, Error> {
        delete_each(&Key::ALL, Key::name, |key| self.delete(key))
    }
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

/// Deletes every value in [`Key::ALL`] through [`TokenStore::delete_all`] and returns how many stored items existed.
/// A failed delete does not stop the others; the error then names each one that failed. Nothing outside bmac's
/// service is touched.
pub fn sign_out(store: &dyn TokenStore) -> Result<usize, Error> {
    store.delete_all()
}

/// Generic over the key so the Keychain store can pass account names, and tests can cover a failure in the middle
/// of a list.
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
