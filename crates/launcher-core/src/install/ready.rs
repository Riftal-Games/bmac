//! [`make_ready`]: a game version and the launch files its recipe needs, in one download with one total.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::{
    DownloadLock, Event, InstallError, check_folders, free_space, install_planned, make_room,
};
use crate::endpoints::Google;
use crate::google::play::PlayError;
use crate::google::play::delivery::{self, DeliveryError};
use crate::http::Http;
use crate::keychain::TokenStore;
use crate::launch_files::{FetchError, LaunchFiles, Missing};
use crate::paths;

/// Downloads `name` as [`super::download_version`] does, unless it is installed, then those of `launch_files` that are
/// missing or not the expected build, and returns the version folder. Refuses as already installed only when nothing
/// is left to fetch, and with [`DownloadError::InUse`](crate::download::DownloadError::InUse) while another download of
/// the version runs.
///
/// One [`Event::Planned`] counts both. Each launch file then sends [`Event::File`] and [`Event::Progress`], named by
/// its source id (`libmaesdk`, `playfab`, `graphics`, `mod`), after the version's own events.
///
/// A launch file that fails leaves the version and the launch files fetched before it in place, so the next call
/// fetches only the rest. Google refusing the account for a substitute's version (not signed in, terms) fails as it
/// does for the version, and terms are never accepted. A linked substitutes folder is refused before the version's
/// download starts.
#[allow(clippy::too_many_arguments)]
pub fn make_ready(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
    data_dir: &Path,
    name: &str,
    version_code: u64,
    launch_files: &LaunchFiles,
    on_event: &mut dyn FnMut(Event<'_>),
    cancel: &AtomicBool,
) -> Result<PathBuf, ReadyError> {
    check_folders(data_dir, name)?;
    // Held until the launch files are in place too, so a second run cannot start on those.
    let lock = DownloadLock::take(data_dir, name)?;
    let versions = paths::versions_dir(data_dir);
    let missing = launch_files.missing(data_dir);
    match make_room(&versions, name, cancel) {
        Err(InstallError::AlreadyInstalled { .. }) if !missing.is_empty() => {
            // Asked before the first event, so a refusal by Google sends none, as for the version itself.
            let plans = missing.plan(http, google, store)?;
            on_event(planned(0, 0, &missing));
            missing.fetch(http, &plans, on_event, cancel)?;
            return Ok(versions.join(name));
        }
        result => result?,
    }
    missing
        .check_folders()
        .map_err(|_| InstallError::LinkedFolder {
            folder: "substitutes",
        })?;
    let plan = delivery::plan(http, google, store, version_code).map_err(InstallError::Plan)?;
    on_event(planned(plan.files().count(), plan.total_size(), &missing));
    let folder = install_planned(
        http,
        &plan,
        data_dir,
        name,
        &lock,
        on_event,
        cancel,
        &free_space,
    )?;
    let plans = missing.plan(http, google, store)?;
    missing.fetch(http, &plans, on_event, cancel)?;
    Ok(folder)
}

/// `files` APKs of `total` bytes, and what is missing beside them.
fn planned(files: usize, total: u64, missing: &Missing<'_>) -> Event<'static> {
    Event::Planned {
        files: files + missing.count(),
        total: total.saturating_add(missing.total()),
    }
}

/// Why [`make_ready`] failed. Holds no URL, cookie or token.
#[derive(Debug)]
pub enum ReadyError {
    /// Refused or failed as a version download is, before any launch file was fetched. What that says of the
    /// version on disk:
    /// - [`InstallError::AlreadyInstalled`]: it and every launch file are in place.
    /// - [`InstallError::BadName`], or [`InstallError::LinkedFolder`] for any folder but `substitutes`: refused
    ///   before the version was looked for, so it is as it was.
    /// - [`InstallError::Download`] naming the version, not one of its files: another download of it runs, its
    ///   download folder cannot be used, or the wait for the versions folder was cancelled. The version is as it was.
    /// - [`InstallError::Plan`] holding Google Play refusing the account (not signed in, terms not accepted, terms
    ///   changed): that refusal comes the same way for the version and for a substitute's version, so the version
    ///   may be on disk, from an earlier call or from this one when the refusal came after its download.
    /// - Anything else, the `substitutes` link included: the version is not on disk.
    Version(InstallError),
    /// The version is on disk, and a launch file could not be fetched. Those fetched before it are in place.
    LaunchFiles(FetchError),
}

impl From<InstallError> for ReadyError {
    fn from(error: InstallError) -> Self {
        Self::Version(error)
    }
}

impl From<FetchError> for ReadyError {
    /// Google refusing the account is the same for every version, so it comes as the version's own. Any other
    /// failure asking for a substitute's version is the launch file's.
    fn from(error: FetchError) -> Self {
        let refused = |error| Self::Version(InstallError::Plan(DeliveryError::Setup(error)));
        match error {
            FetchError::SignInNeeded { .. } => refused(PlayError::NotSignedIn),
            FetchError::Plan {
                error:
                    DeliveryError::Setup(
                        error @ (PlayError::NotSignedIn
                        | PlayError::TermsNotAccepted
                        | PlayError::TermsChanged),
                    ),
                ..
            } => refused(error),
            error => Self::LaunchFiles(error),
        }
    }
}

impl fmt::Display for ReadyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version(error) => write!(f, "{error}"),
            Self::LaunchFiles(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ReadyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Version(error) => std::error::Error::source(error),
            Self::LaunchFiles(error) => std::error::Error::source(error),
        }
    }
}
