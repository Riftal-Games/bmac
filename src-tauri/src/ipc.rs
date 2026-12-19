//! What every command shares: the main-window check, the token store held in app state, and the fixed error
//! kinds the UI sees. An error kind is a fixed string: never Google's text, a URL, a cookie, a token or an id.

use std::io;
use std::sync::Arc;

use launcher_core::apk::extract::ExtractError;
use launcher_core::download::DownloadError;
use launcher_core::google::auth::AuthError;
use launcher_core::google::checkin::CheckinError;
use launcher_core::google::play::PlayError;
use launcher_core::google::play::delivery::DeliveryError;
use launcher_core::google::signin;
use launcher_core::install::InstallError;
use launcher_core::keychain::{self, Backend, KeychainStore, MemoryStore, TokenStore};
use launcher_core::profiles::ProfileError;
use launcher_core::versiondb::VersionDbError;
use serde::Serialize;

#[cfg(test)]
mod tests;

/// The only window whose page may call bmac commands. The Google sign-in window and any other get `forbidden`.
pub const MAIN_WINDOW: &str = "main";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The caller is not the main window.
    Forbidden,
    Cancelled,
    TimedOut,
    Refused,
    Network,
    Store,
    Window,
    NotSignedIn,
    /// Google Play setup has not run for this account; `google_setup` runs it.
    NotCheckedIn,
    /// Google asks for its terms to be accepted, and only the terms screen's Accept button accepts them.
    TermsNotAccepted,
    /// The terms Google asks for are not the ones the terms screen showed, so nothing was accepted.
    TermsChanged,
    /// The account does not own the game, or Google Play does not offer it this version.
    NotOffered,
    /// The version name is not in the version list.
    UnknownVersion,
    AlreadyInstalled,
    /// The version name is not a plain version name.
    BadName,
    /// A profile name is empty after trimming, too long, or holds characters that draw nothing.
    BadProfileName,
    /// No profile has the id, as when another bmac deleted it.
    UnknownProfile,
    /// The only profile cannot be deleted, so one is always selected.
    LastProfile,
    /// A download is running; one runs at a time.
    Busy,
    NoSpace,
    /// A downloaded file is not the one Google Play described.
    CheckFailed,
    Disk,
    /// bmac cannot write a game version's files: a folder it writes to is a symbolic link, or a write failed for a
    /// reason other than a full disk.
    FolderUnwritable,
    /// Google's answer, a downloaded file, or the profiles file cannot be used. A profiles file from a newer bmac
    /// is this kind too.
    Unusable,
    /// The profile has no game version.
    NoVersion,
    /// The profile's game version is not installed.
    NotInstalled,
    /// bmac does not know how to start the profile's game version.
    NoRecipe,
    /// The engine is not built, or not the build bmac expects.
    EngineMissing,
    /// A launch file is missing.
    FilesMissing,
    /// A launch file is not the build bmac expects, or a file the launch must not find is there.
    FilesWrong,
    /// A game runs, started by this app or another bmac process; one runs at a time.
    Playing,
    /// The work stopped unexpectedly.
    Internal,
}

/// Refuses every window but [`MAIN_WINDOW`]; each command calls it first, before it reads anything.
pub fn main_only(label: &str) -> Result<(), ErrorKind> {
    if label == MAIN_WINDOW {
        Ok(())
    } else {
        Err(ErrorKind::Forbidden)
    }
}

pub type Store = Arc<dyn TokenStore + Send + Sync>;

/// The one token store of the app, built once at start, so that with `BMAC_TOKEN_STORE=memory` a sign-in is
/// still there for the next command.
pub struct Tokens(Result<Store, keychain::Error>);

impl Tokens {
    pub fn from_env() -> Self {
        Self::new(Backend::from_env())
    }

    pub fn new(backend: Result<Backend, keychain::Error>) -> Self {
        Self(backend.map(|backend| -> Store {
            match backend {
                Backend::Keychain => Arc::new(KeychainStore::google()),
                Backend::Memory => Arc::new(MemoryStore::default()),
            }
        }))
    }

    pub fn store(&self) -> Result<Store, keychain::Error> {
        self.0.clone()
    }
}

/// Runs `work` on the blocking pool: Keychain calls can wait on a system prompt and Google calls on the network.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ErrorKind> + Send + 'static,
) -> Result<T, ErrorKind> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| ErrorKind::Internal)?
}

impl From<signin::ErrorKind> for ErrorKind {
    fn from(kind: signin::ErrorKind) -> Self {
        match kind {
            signin::ErrorKind::Cancelled => Self::Cancelled,
            signin::ErrorKind::TimedOut => Self::TimedOut,
            signin::ErrorKind::Refused => Self::Refused,
            signin::ErrorKind::Network => Self::Network,
            signin::ErrorKind::Store => Self::Store,
            signin::ErrorKind::Window => Self::Window,
        }
    }
}

impl From<&AuthError> for ErrorKind {
    fn from(error: &AuthError) -> Self {
        signin::ErrorKind::from(error).into()
    }
}

impl From<keychain::Error> for ErrorKind {
    fn from(_: keychain::Error) -> Self {
        Self::Store
    }
}

impl From<CheckinError> for ErrorKind {
    fn from(error: CheckinError) -> Self {
        match error {
            CheckinError::NotSignedIn | CheckinError::NoEmail => Self::NotSignedIn,
            CheckinError::ServiceToken(error) => (&error).into(),
            CheckinError::Http(_) => Self::Network,
            CheckinError::Unreadable | CheckinError::Missing(_) => Self::Unusable,
            CheckinError::Store(_) => Self::Store,
        }
    }
}

impl From<PlayError> for ErrorKind {
    fn from(error: PlayError) -> Self {
        match error {
            PlayError::NotSignedIn | PlayError::NoEmail => Self::NotSignedIn,
            PlayError::TermsNotAccepted => Self::TermsNotAccepted,
            PlayError::NotCheckedIn => Self::NotCheckedIn,
            PlayError::ServiceToken(error) => (&error).into(),
            PlayError::Http(_) => Self::Network,
            PlayError::Refused(_) => Self::Refused,
            PlayError::Unreadable | PlayError::Missing(_) => Self::Unusable,
            PlayError::Store(_) => Self::Store,
            PlayError::TermsChanged => Self::TermsChanged,
        }
    }
}

impl From<DeliveryError> for ErrorKind {
    fn from(error: DeliveryError) -> Self {
        match error {
            DeliveryError::Setup(error) | DeliveryError::Request(error) => error.into(),
            DeliveryError::NotOffered { .. } => Self::NotOffered,
            DeliveryError::BadPlan(_) => Self::Unusable,
        }
    }
}

impl From<VersionDbError> for ErrorKind {
    fn from(error: VersionDbError) -> Self {
        match error {
            VersionDbError::Http(_) => Self::Network,
            VersionDbError::Parse(_) => Self::Unusable,
            VersionDbError::NotListed => Self::UnknownVersion,
        }
    }
}

impl From<ProfileError> for ErrorKind {
    fn from(error: ProfileError) -> Self {
        match error {
            ProfileError::BadName => Self::BadProfileName,
            ProfileError::BadVersion => Self::BadName,
            ProfileError::UnknownId { .. } => Self::UnknownProfile,
            ProfileError::LastProfile => Self::LastProfile,
            ProfileError::LinkedFolder
            | ProfileError::LinkedFile
            | ProfileError::Read(_)
            | ProfileError::Write(_)
            | ProfileError::Versions(_) => Self::Disk,
            ProfileError::Invalid(_) | ProfileError::NewerSchema { .. } => Self::Unusable,
        }
    }
}

impl From<InstallError> for ErrorKind {
    fn from(error: InstallError) -> Self {
        match error {
            InstallError::BadName => Self::BadName,
            InstallError::AlreadyInstalled { .. } => Self::AlreadyInstalled,
            InstallError::LinkedFolder { .. } => Self::FolderUnwritable,
            InstallError::FreeSpace(_) => Self::Disk,
            InstallError::Plan(error) => error.into(),
            InstallError::Download { error, .. } => match error {
                DownloadError::NoSpace { .. } => Self::NoSpace,
                DownloadError::SizeMismatch { .. } | DownloadError::HashMismatch => {
                    Self::CheckFailed
                }
                DownloadError::FreeSpaceUnknown => Self::Disk,
                DownloadError::Disk(kind) => write_failure(kind),
                DownloadError::Cancelled => Self::Cancelled,
                // Google's plan gives https addresses, so a plain http one comes from a redirect on the way, such
                // as a captive portal's.
                DownloadError::NotHttps
                | DownloadError::Http(_)
                | DownloadError::TooManyRedirects
                | DownloadError::BadResponse
                | DownloadError::BadRange => Self::Network,
                // `DownloadError` is `#[non_exhaustive]`, so a match outside launcher-core needs this arm. A
                // variant this file does not know yet is a gap here, not the user's network.
                _ => Self::Internal,
            },
            InstallError::WrongVersion => Self::CheckFailed,
            InstallError::Extract(error) => match error {
                ExtractError::TooLarge { .. } => Self::NoSpace,
                ExtractError::VersionExists { .. } => Self::AlreadyInstalled,
                // `Open` reads an APK bmac itself just wrote and checked.
                ExtractError::Open { .. } => Self::Disk,
                ExtractError::LinkedFolder { .. } => Self::FolderUnwritable,
                ExtractError::Write(error) => write_failure(error.kind()),
                ExtractError::Zip { .. }
                | ExtractError::Manifest { .. }
                | ExtractError::DuplicateNames { .. }
                | ExtractError::NoBase
                | ExtractError::SeveralBases
                | ExtractError::RepeatedSplit { .. }
                | ExtractError::NotAGame { .. }
                | ExtractError::MixedPackage { .. }
                | ExtractError::MixedVersionCode { .. }
                | ExtractError::NoVersionName
                | ExtractError::Entry { .. }
                | ExtractError::Collision { .. }
                | ExtractError::TooManyEntries { .. }
                | ExtractError::NoGameLibrary => Self::Unusable,
                // A plan always has a base file, so launcher-core never extracts an empty list.
                ExtractError::NoApks => Self::Internal,
            },
        }
    }
}

/// A failed write is `no_space` only when the disk or the user's quota is full; anything else is a folder bmac
/// cannot write to.
fn write_failure(kind: io::ErrorKind) -> ErrorKind {
    match kind {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => ErrorKind::NoSpace,
        _ => ErrorKind::FolderUnwritable,
    }
}
