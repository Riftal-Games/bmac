//! What every command shares: the main-window check, the token store held in app state, and the fixed error
//! kinds the UI sees. An error kind is a fixed string: never Google's text, a URL, a cookie, a token or an id.

use std::io;
use std::sync::Arc;

use launcher_core::apk::extract::ExtractError;
use launcher_core::apk::remote::RemoteZipError;
use launcher_core::content::archive::ArchiveError;
use launcher_core::content::{ContentError, CopyError};
use launcher_core::download::DownloadError;
use launcher_core::google::auth::{AuthError, Refusal};
use launcher_core::google::checkin::CheckinError;
use launcher_core::google::play::PlayError;
use launcher_core::google::play::delivery::DeliveryError;
use launcher_core::google::signin;
use launcher_core::http::HttpError;
use launcher_core::install::{InstallError, ReadyError};
use launcher_core::installed::DeleteError;
use launcher_core::keychain::{self, Backend, KeychainStore, MemoryStore, TokenStore};
use launcher_core::launch::LaunchError;
use launcher_core::launch_files::FetchError;
use launcher_core::profiles::{BadWindowSize, DeleteDataError, DuplicateError, ProfileError};
use launcher_core::version_import::ImportError;
use launcher_core::versiondb::VersionDbError;
use serde::Serialize;

mod apk_import;
#[cfg(test)]
mod tests;

pub use apk_import::ApkImportFailure;

/// The only window whose page may call bmac commands. The Google sign-in window and any other get `forbidden`.
pub const MAIN_WINDOW: &str = "main";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The caller is not the main window.
    Forbidden,
    Cancelled,
    TimedOut,
    /// Google refused, or a download was sent on to a server bmac does not download from.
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
    /// The version name is not in the version list or, for a delete, not an installed version's.
    UnknownVersion,
    AlreadyInstalled,
    /// The version name is not a plain version name.
    BadName,
    /// A profile name is empty after trimming, too long, or holds characters that draw nothing.
    BadProfileName,
    /// A window size is smaller or larger than bmac saves.
    BadWindowSize,
    /// No profile has the id, as when another bmac deleted it.
    UnknownProfile,
    /// No world or pack has the id, as when it was deleted elsewhere, or the kind asked for is not one bmac knows.
    UnknownItem,
    /// The file to import holds no world or pack bmac knows, or is an add-on with the same pack twice.
    NotContent,
    /// The pack to import is of a kind bmac does not import, such as a skin pack.
    UnsupportedContent,
    /// The file or folder to import holds or unpacks to more, holds more files or folders, or has a longer list of
    /// them, than bmac allows.
    TooLarge,
    /// The folder to import is not a game version: a part every version has is missing or cannot be used.
    NotAVersion,
    /// An APK of the set to import is missing. The failure names it.
    MissingApk,
    /// The APKs to import are not one set: two of them are the same part, or they are of different apps or versions.
    MixedApks,
    /// A file to import is no APK, or a damaged one.
    BadApk,
    /// The APKs to import are of another app than the game.
    OtherApp,
    /// An APK to import does not carry Minecraft's own signature.
    NotGenuine,
    /// The folder or an APK to import is in the folder bmac keeps its game versions in, or the folder holds that one.
    OwnFolder,
    /// The only profile cannot be deleted, so one is always selected.
    LastProfile,
    /// The profile's worlds, packs or options, or the game version to import, changed while they were copied. Trying
    /// again can help.
    Changed,
    /// The profile's worlds, packs or options, or the game version to import, hold a link, something else that is
    /// neither a file nor a folder, or a name bmac cannot copy.
    Uncopyable,
    /// The app downloads, imports or deletes a version, one at a time, or another bmac downloads the same version or
    /// launch file, or kept the versions folder in use for too long.
    Busy,
    NoSpace,
    /// A downloaded file is not the one Google Play or the launch files' source described.
    CheckFailed,
    Disk,
    /// bmac cannot write or delete a game version's files or a profile's data: a folder they are in is a symbolic link,
    /// or a write failed for a reason other than a full disk.
    FolderUnwritable,
    /// Google's answer, a downloaded file, a file to import, or the profiles file cannot be used. A profiles file
    /// from a newer bmac is this kind too.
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
            // Google Play's answer to a service token that launcher-core had just fetched anew, or to an acceptance it
            // sends once: the account's sign-in itself is no longer taken.
            PlayError::Http(HttpError::Status(401)) => Self::NotSignedIn,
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

impl From<BadWindowSize> for ErrorKind {
    fn from(_: BadWindowSize) -> Self {
        Self::BadWindowSize
    }
}

impl From<DuplicateError> for ErrorKind {
    fn from(error: DuplicateError) -> Self {
        match error {
            DuplicateError::Profiles(error) => error.into(),
            DuplicateError::Claim(error) => claim_failure(error),
            DuplicateError::Copy(error) => match error {
                CopyError::Changed => Self::Changed,
                // A link in place of `minecraftWorlds`, say, is no more copyable than one inside it.
                CopyError::Uncopyable { .. }
                | CopyError::Content(ContentError::LinkedFolder { .. }) => Self::Uncopyable,
                CopyError::Content(error) => error.into(),
            },
        }
    }
}

impl From<DeleteDataError> for ErrorKind {
    /// `folder_unwritable` and `no_space` always mean that the profile is still listed with all its data; after `disk`
    /// it may be gone from the list.
    fn from(error: DeleteDataError) -> Self {
        match error {
            DeleteDataError::Profiles(error) => error.into(),
            DeleteDataError::Claim(error) => claim_failure(error),
            DeleteDataError::LinkedFolder { .. } => Self::FolderUnwritable,
            DeleteDataError::Move(error) => write_failure(error.kind()),
            DeleteDataError::Leftover(_) | DeleteDataError::NotMoved(_) => Self::Disk,
        }
    }
}

impl From<DeleteError> for ErrorKind {
    /// `folder_unwritable` always means that the installed list is as it was; after `disk` the version may be gone.
    fn from(error: DeleteError) -> Self {
        match error {
            DeleteError::BadName => Self::BadName,
            DeleteError::NotInstalled { .. } => Self::UnknownVersion,
            DeleteError::Claim(error) => claim_failure(error),
            DeleteError::InUse => Self::Busy,
            DeleteError::LinkedFolder { .. } | DeleteError::Write(_) => Self::FolderUnwritable,
            DeleteError::List(_) | DeleteError::Leftover { .. } => Self::Disk,
        }
    }
}

impl From<ImportError> for ErrorKind {
    /// `disk` is about the picked folder, which bmac could not read; `folder_unwritable` and `no_space` are about bmac's
    /// own versions folder. After any kind nothing of the import is installed.
    fn from(error: ImportError) -> Self {
        match error {
            ImportError::NotAVersion(_) => Self::NotAVersion,
            ImportError::Open(_) | ImportError::Read { .. } => Self::Disk,
            ImportError::Changed => Self::Changed,
            ImportError::Item { .. } => Self::Uncopyable,
            ImportError::TooManyFiles { .. } | ImportError::TooLarge { .. } => Self::TooLarge,
            ImportError::AlreadyInstalled { .. } => Self::AlreadyInstalled,
            ImportError::Overlaps => Self::OwnFolder,
            ImportError::InUse => Self::Busy,
            ImportError::LinkedFolder { .. } => Self::FolderUnwritable,
            ImportError::Write(error) => write_failure(error.kind()),
        }
    }
}

/// Why the claim on the running game was refused. Any reason but a running game means bmac could not tell whether one
/// runs, which is `disk` for an import too.
fn claim_failure(error: LaunchError) -> ErrorKind {
    match error {
        LaunchError::Playing { .. } => ErrorKind::Playing,
        _ => ErrorKind::Disk,
    }
}

impl From<ContentError> for ErrorKind {
    /// A profiles file that is not JSON or comes from a newer bmac is `unusable`; one the system will not open or
    /// that is a link is `disk`, as the profile commands report it. A running game that could not be checked for is
    /// `disk` too.
    fn from(error: ContentError) -> Self {
        match error {
            ContentError::UnknownProfile { .. } => Self::UnknownProfile,
            ContentError::LinkedFolder { .. }
            | ContentError::Read(_)
            | ContentError::GameCheck(_) => Self::Disk,
            ContentError::Profiles(error) => error.into(),
            ContentError::UnknownItem { .. } => Self::UnknownItem,
            ContentError::NotContent | ContentError::RepeatedPack => Self::NotContent,
            ContentError::Unsupported => Self::UnsupportedContent,
            ContentError::Archive(error) => (*error).into(),
            ContentError::Playing => Self::Playing,
            ContentError::Write(error) => write_failure(error.kind()),
        }
    }
}

impl From<ArchiveError> for ErrorKind {
    fn from(error: ArchiveError) -> Self {
        match error {
            ArchiveError::Content(error) => error.into(),
            ArchiveError::Open(_) => Self::Disk,
            ArchiveError::NotAFile | ArchiveError::Zip(_) => Self::NotContent,
            ArchiveError::DuplicateNames
            | ArchiveError::Entry { .. }
            | ArchiveError::Collision { .. } => Self::Unusable,
            ArchiveError::TooManyEntries { .. }
            | ArchiveError::TooManyFolders { .. }
            | ArchiveError::DirectoryTooLarge { .. }
            | ArchiveError::FileTooLarge { .. }
            | ArchiveError::TooLarge { .. } => Self::TooLarge,
            ArchiveError::Write(error) => write_failure(error.kind()),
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
            InstallError::Download { error, .. } => download_failure(error),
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

impl From<FetchError> for ErrorKind {
    fn from(error: FetchError) -> Self {
        match error {
            FetchError::Download { error, .. } => download_failure(error),
            FetchError::WrongBuild { .. } => Self::CheckFailed,
            FetchError::Write { source, .. } => write_failure(source.kind()),
            FetchError::LinkedFolder { .. } => Self::FolderUnwritable,
            FetchError::SignInNeeded { .. } => Self::NotSignedIn,
            FetchError::Plan { error, .. } => error.into(),
            FetchError::Entry { error, .. } => match error {
                RemoteZipError::Read(error) => download_failure(error),
                RemoteZipError::SizeMismatch | RemoteZipError::CrcMismatch => Self::CheckFailed,
                RemoteZipError::Disk(kind) => write_failure(kind),
                RemoteZipError::Cancelled => Self::Cancelled,
                RemoteZipError::SourceChanged
                | RemoteZipError::NotAZip
                | RemoteZipError::Zip64
                | RemoteZipError::CentralDirectoryTooLarge { .. }
                | RemoteZipError::Damaged
                | RemoteZipError::NoEntry
                | RemoteZipError::DuplicateEntry
                | RemoteZipError::Encrypted
                | RemoteZipError::Compression
                | RemoteZipError::TooLarge { .. }
                | RemoteZipError::NameMismatch => Self::Unusable,
                // `#[non_exhaustive]`, as `DownloadError` is.
                _ => Self::Internal,
            },
            FetchError::Archive { .. } => Self::Unusable,
            // The recipes and the sources table are compiled into bmac, or a developer's override in a debug
            // build, so these are bmac's own fault, not the user's.
            FetchError::Launch(_)
            | FetchError::BadSources { .. }
            | FetchError::ConflictingRecipes { .. } => Self::Internal,
            // `#[non_exhaustive]`, as `DownloadError` is.
            _ => Self::Internal,
        }
    }
}

impl From<ReadyError> for ErrorKind {
    /// Google Play refusing the account comes as the version's error or a launch file's, depending on which
    /// request met it first; both shapes ask the user for the same step, so both give the same kind.
    fn from(error: ReadyError) -> Self {
        let delivery = match &error {
            ReadyError::Version(InstallError::Plan(error))
            | ReadyError::LaunchFiles(FetchError::Plan { error, .. }) => Some(error),
            _ => None,
        };
        if let Some(kind) = delivery.and_then(account_step) {
            return kind;
        }
        match error {
            ReadyError::Version(error) => error.into(),
            ReadyError::LaunchFiles(error) => error.into(),
        }
    }
}

/// What the user must do when Google Play refuses the account during a download: sign in again, or accept the
/// terms. `None` for any other failure.
fn account_step(error: &DeliveryError) -> Option<ErrorKind> {
    let (DeliveryError::Setup(error) | DeliveryError::Request(error)) = error else {
        return None;
    };
    match error {
        // The UI runs Google Play's setup, the device's check-in included, whenever it sees a new sign-in, so
        // signing in again also fixes a missing check-in.
        PlayError::NotSignedIn
        | PlayError::NoEmail
        | PlayError::NotCheckedIn
        | PlayError::ServiceToken(AuthError::Refused(Refusal::BadAuthentication)) => {
            Some(ErrorKind::NotSignedIn)
        }
        PlayError::TermsNotAccepted => Some(ErrorKind::TermsNotAccepted),
        PlayError::TermsChanged => Some(ErrorKind::TermsChanged),
        _ => None,
    }
}

fn download_failure(error: DownloadError) -> ErrorKind {
    match error {
        DownloadError::NoSpace { .. } => ErrorKind::NoSpace,
        DownloadError::SizeMismatch { .. } | DownloadError::HashMismatch => ErrorKind::CheckFailed,
        DownloadError::FreeSpaceUnknown => ErrorKind::Disk,
        DownloadError::Disk(kind) => write_failure(kind),
        DownloadError::Cancelled => ErrorKind::Cancelled,
        DownloadError::InUse => ErrorKind::Busy,
        DownloadError::HostNotAllowed => ErrorKind::Refused,
        // Google's plan and the launch files' sources give https addresses, so a plain http one comes from a
        // redirect on the way, such as a captive portal's.
        DownloadError::NotHttps
        | DownloadError::Http(_)
        | DownloadError::TooManyRedirects
        | DownloadError::BadResponse
        | DownloadError::BadRange => ErrorKind::Network,
        // Only a ranged read of no bytes or past the end of a `u64` asks for one, which is bmac's own mistake.
        DownloadError::InvalidRange => ErrorKind::Internal,
        // `DownloadError` is `#[non_exhaustive]`, so a match outside launcher-core needs this arm. A variant this
        // file does not know yet is a gap here, not the user's network.
        _ => ErrorKind::Internal,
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
