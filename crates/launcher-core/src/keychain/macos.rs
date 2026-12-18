use security_framework::passwords;

use super::Error;
use super::item::Items;

/// `errSecItemNotFound`.
const ITEM_NOT_FOUND: i32 = -25300;

/// Generic passwords in the login keychain under one service. Only passes bytes through; every rule about what
/// the bytes hold lives in [`super::KeychainStore`], which tests run against a fake.
#[derive(Debug)]
pub(super) struct LoginKeychain {
    service: &'static str,
}

impl LoginKeychain {
    pub(super) fn new(service: &'static str) -> Self {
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

impl Items for LoginKeychain {
    fn read(&self, account: &str) -> Result<Option<Vec<u8>>, Error> {
        match passwords::get_generic_password(self.service, account) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn write(&self, account: &str, data: &[u8]) -> Result<(), Error> {
        Ok(passwords::set_generic_password(
            self.service,
            account,
            data,
        )?)
    }

    fn remove(&self, account: &str) -> Result<bool, Error> {
        match passwords::delete_generic_password(self.service, account) {
            Ok(()) => Ok(true),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}
