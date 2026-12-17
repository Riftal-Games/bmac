use security_framework::passwords;

use super::{Error, Key, SERVICE, Secret, TokenStore};

/// `errSecItemNotFound`.
const ITEM_NOT_FOUND: i32 = -25300;

/// Generic passwords in the login keychain, one item per [`Key`], all under one service.
#[derive(Debug)]
pub struct KeychainStore {
    service: &'static str,
}

impl KeychainStore {
    /// bmac's Google items, under [`SERVICE`].
    pub fn google() -> Self {
        Self { service: SERVICE }
    }

    #[cfg(test)]
    pub(super) fn for_service(service: &'static str) -> Self {
        Self { service }
    }
}

impl From<security_framework::base::Error> for Error {
    fn from(error: security_framework::base::Error) -> Self {
        Error::Keychain {
            code: error.code(),
            message: error.message().unwrap_or_default(),
        }
    }
}

impl TokenStore for KeychainStore {
    fn get(&self, key: Key) -> Result<Option<Secret>, Error> {
        match passwords::get_generic_password(self.service, key.name()) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(|value| Some(Secret::new(value)))
                .map_err(|_| Error::NotUtf8(key)),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn set(&self, key: Key, value: &Secret) -> Result<(), Error> {
        Ok(passwords::set_generic_password(
            self.service,
            key.name(),
            value.expose().as_bytes(),
        )?)
    }

    fn delete(&self, key: Key) -> Result<bool, Error> {
        match passwords::delete_generic_password(self.service, key.name()) {
            Ok(()) => Ok(true),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}
