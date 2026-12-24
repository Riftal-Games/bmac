//! What the UI learns of a failed APK import. Only the match on `HttpError`, where the compiler asks for one, has a
//! catch-all arm: any other failure launcher-core gains does not compile until it has a kind.

use launcher_core::apk::extract::{EntryProblem, ExtractError};
use launcher_core::google::auth::{AuthError, Refusal};
use launcher_core::google::play::PlayError;
use launcher_core::google::play::delivery::DeliveryError;
use launcher_core::http::HttpError;
use launcher_core::version_import::{ApkImportError, ImportError};
use serde::Serialize;

use super::{ErrorKind, write_failure};

/// What a download calls the APKs that every version has.
const BASE_APK: &str = "base.apk";
const ARM64_APK: &str = "split_config.arm64_v8a.apk";

/// Why an APK import failed: `{"kind": ..., "file": ... | null}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApkImportFailure {
    kind: ErrorKind,
    /// With `missing_apk`, and with no other kind, the name a download gives the APK to add, such as
    /// `split_install_pack.apk`. It is bmac's own or made from Google Play's offer, whose split names launcher-core
    /// checks to be plain ones; never the name of a file the player picked.
    file: Option<String>,
}

impl ApkImportFailure {
    fn missing(file: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::MissingApk,
            file: Some(file.into()),
        }
    }
}

impl From<ErrorKind> for ApkImportFailure {
    fn from(kind: ErrorKind) -> Self {
        Self { kind, file: None }
    }
}

impl From<ApkImportError> for ApkImportFailure {
    /// `disk` is about a picked file, which bmac could not open; `folder_unwritable` and `no_space` are about bmac's own
    /// versions folder. After any kind nothing of the import is installed.
    fn from(error: ApkImportError) -> Self {
        match error {
            ApkImportError::Apks(error) => apks_failure(error),
            ApkImportError::OtherApp { .. } => ErrorKind::OtherApp.into(),
            ApkImportError::BadVersionCode { .. } => ErrorKind::BadApk.into(),
            ApkImportError::NotGenuine { .. } => ErrorKind::NotGenuine.into(),
            ApkImportError::Licence(error) => licence_failure(&error).into(),
            ApkImportError::MissingSplit { split: _, file } => Self::missing(file),
            // Of an APK this is only a version name that cannot be a folder's.
            ApkImportError::Import(ImportError::NotAVersion(_)) => ErrorKind::BadApk.into(),
            ApkImportError::Import(error) => ErrorKind::from(error).into(),
        }
    }
}

fn apks_failure(error: ExtractError) -> ApkImportFailure {
    let kind = match error {
        ExtractError::NoBase => return ApkImportFailure::missing(BASE_APK),
        ExtractError::NoGameLibrary => return ApkImportFailure::missing(ARM64_APK),
        ExtractError::SeveralBases
        | ExtractError::RepeatedSplit { .. }
        | ExtractError::MixedPackage { .. }
        | ExtractError::MixedVersionCode { .. } => ErrorKind::MixedApks,
        ExtractError::NotAGame { .. } => ErrorKind::OtherApp,
        ExtractError::TooManyEntries { .. } | ExtractError::TooLarge { .. } => ErrorKind::TooLarge,
        ExtractError::Entry { problem, .. } => match problem {
            EntryProblem::TooLarge { .. } => ErrorKind::TooLarge,
            EntryProblem::Name(_)
            | EntryProblem::Symlink
            | EntryProblem::SpecialFile
            | EntryProblem::DirectoryWithData
            | EntryProblem::Encrypted
            | EntryProblem::Compression
            | EntryProblem::SizeMismatch
            | EntryProblem::Read(_) => ErrorKind::BadApk,
        },
        ExtractError::Zip { .. }
        | ExtractError::Manifest { .. }
        | ExtractError::DuplicateNames { .. }
        | ExtractError::NoVersionName
        | ExtractError::Collision { .. } => ErrorKind::BadApk,
        ExtractError::Open { .. } => ErrorKind::Disk,
        ExtractError::VersionExists { .. } => ErrorKind::AlreadyInstalled,
        ExtractError::LinkedFolder { .. } => ErrorKind::FolderUnwritable,
        ExtractError::Write(error) => write_failure(error.kind()),
        // A pick is a cancel or at least one file.
        ExtractError::NoApks => ErrorKind::Internal,
    };
    kind.into()
}

/// Why Google Play did not confirm that the account may download the version: `not_signed_in` only for what signing in
/// again cures, `network` only when Google was not reached, and `unusable` for an answer that says neither yes nor no.
fn licence_failure(error: &DeliveryError) -> ErrorKind {
    let error = match error {
        DeliveryError::Setup(error) | DeliveryError::Request(error) => error,
        DeliveryError::NotOffered { .. } => return ErrorKind::NotOffered,
        DeliveryError::BadPlan(_) => return ErrorKind::Unusable,
    };
    match error {
        // The UI runs Google Play's setup after each sign-in, so signing in also fixes a missing check-in.
        PlayError::NotSignedIn
        | PlayError::NoEmail
        | PlayError::NotCheckedIn
        | PlayError::ServiceToken(AuthError::Refused(Refusal::BadAuthentication))
        | PlayError::Http(HttpError::Status(401)) => ErrorKind::NotSignedIn,
        PlayError::TermsNotAccepted => ErrorKind::TermsNotAccepted,
        PlayError::TermsChanged => ErrorKind::TermsChanged,
        PlayError::Refused(_)
        | PlayError::ServiceToken(AuthError::Refused(
            Refusal::MissingDroidguard | Refusal::Other,
        )) => ErrorKind::Refused,
        PlayError::Store(_) | PlayError::ServiceToken(AuthError::Store(_)) => ErrorKind::Store,
        PlayError::Http(error) | PlayError::ServiceToken(AuthError::Http(error)) => match error {
            HttpError::Connect | HttpError::Timeout | HttpError::Tls | HttpError::Io(_) => {
                ErrorKind::Network
            }
            HttpError::Status(_)
            | HttpError::TooLarge
            | HttpError::InvalidUrl
            | HttpError::NotHttps
            | HttpError::Other => ErrorKind::Unusable,
            // `HttpError` is `#[non_exhaustive]`. A variant this file does not know yet is a gap here, not the user's
            // network.
            _ => ErrorKind::Internal,
        },
        PlayError::Unreadable
        | PlayError::Missing(_)
        | PlayError::ServiceToken(AuthError::Missing(_)) => ErrorKind::Unusable,
    }
}
