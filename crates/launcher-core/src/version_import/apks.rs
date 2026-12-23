//! Imports a game version from the base and split APK files the player already has (ADR-002, option B).
//!
//! Only behind a Google Play licence check (ADR-002, question 2): [`import_apks`] asks Google Play for the version code
//! in the base APK's manifest, with the same request a download starts with, and writes nothing until Google has
//! offered that version to the signed-in account. Any other outcome refuses the import. The check is part of the one
//! public function, and nothing turns it off.
//!
//! The offer also names the version's splits. One that Google Play delivers to every device, such as `install_pack` with
//! most of the game's assets, has to be among the files, as the version would be listed but not work without it.
//!
//! [`extract::extract_version`] does the rest, with its own refusals and limits. It is given a temp folder in `versions`
//! as its data folder, so that what it read out of the APKs can be compared with what Google was asked about before it
//! becomes a version: the files can change in between. The temp folder has the name of an extraction's, so a killed
//! import is cleaned up as one, and the version gets its place as an imported folder does.
//!
//! What the check cannot show: a manifest can claim any version code and split, and nothing here looks at who signed an APK.

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, BufReader};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use rustix::fs::OFlags;

use super::copy::TempDir;
use super::source::Stamp;
use super::{ImportError, LOCK_WAIT, NotAVersion, Step, is_in, put_in_place, refuse_link};
use crate::apk::extract::{self, ExtractError, GAME_LIBRARY, Limits};
use crate::apk::{self, ApkInfo};
use crate::endpoints::Google;
use crate::google::auth::AuthError;
use crate::google::play::PlayError;
use crate::google::play::delivery::{self, DeliveryError, PACKAGE, Plan};
use crate::http::{Http, HttpError};
use crate::install::{self, VersionsLock};
use crate::keychain::TokenStore;
use crate::paths;

/// Installs the game version in `apks`, one base APK and its splits in any order, and returns its name, which comes
/// from the base APK's manifest.
///
/// Asks Google Play first whether the account in `store` may download that version, and refuses the import unless it
/// offers it. Never accepts Google Play's terms. Refuses an installed version without asking. The files are only read.
pub fn import_apks<P: AsRef<Path>>(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
    data_dir: &Path,
    apks: &[P],
) -> Result<String, ApkImportError> {
    import_with(
        &|version_code| delivery::plan(http, google, store, version_code),
        data_dir,
        apks,
        &install::free_space,
        LOCK_WAIT,
        &mut |_| {},
    )
}

/// [`import_apks`] with Google Play asked through `ask` and the free disk space read through `free_space`.
pub(super) fn import_with<P: AsRef<Path>>(
    ask: &dyn Fn(u64) -> Result<Plan, DeliveryError>,
    data_dir: &Path,
    apks: &[P],
    free_space: &dyn Fn(&Path) -> io::Result<u64>,
    lock_wait: Duration,
    reached: &mut dyn FnMut(Step),
) -> Result<String, ApkImportError> {
    let versions = paths::versions_dir(data_dir);
    refuse_link(data_dir, "data")?;
    refuse_link(&versions, "versions")?;
    let picked = Picked::look(apks)?;
    let name = picked.version_name()?;
    install::is_replaceable(&versions.join(name), name).map_err(ImportError::from)?;
    refuse_in_versions(apks, &versions)?;

    let version_code = u64::from(picked.base.version_code());
    let plan = ask(version_code).map_err(ApkImportError::Licence)?;
    if plan.version_code() != version_code {
        return Err(ApkImportError::Licence(DeliveryError::BadPlan(
            "it is for another version",
        )));
    }
    picked.has_every_common_split(&plan)?;
    reached(Step::Planned);

    fs::create_dir_all(&versions).map_err(ImportError::Write)?;
    VersionsLock::remove_leftovers_if_free(&versions);
    let temp = TempDir::create(&versions, name).map_err(ImportError::Write)?;
    let limits = install::limits_for(free_space(temp.path()).map_err(ImportError::Write)?);
    let extracted = extract::extract_version(apks, temp.path(), &limits);
    reached(Step::AllCopied);
    // Asked before a failure is looked at, as a change is what can make a sound APK unreadable.
    if !picked.is_unchanged(apks) {
        return Err(ImportError::Changed.into());
    }
    let extracted = extracted.map_err(|error| ApkImportError::from_extraction(error, &limits))?;
    // The extraction reads the manifest once more, and what it read is what would be installed.
    if extracted.info != picked.base {
        return Err(ImportError::Changed.into());
    }
    reached(Step::Checked);

    put_in_place(&versions, name, lock_wait, reached, |target| {
        fs::rename(&extracted.path, target)
    })?;
    Ok(name.to_owned())
}

/// Refuses an APK in `versions`, where an import replaces and cleans up folders and could delete it.
fn refuse_in_versions<P: AsRef<Path>>(apks: &[P], versions: &Path) -> Result<(), ImportError> {
    if !versions.exists() {
        return Ok(());
    }
    for path in apks {
        let path = fs::canonicalize(path).map_err(|_| ImportError::Changed)?;
        if is_in(&path, versions).map_err(ImportError::Write)? {
            return Err(ImportError::Overlaps);
        }
    }
    Ok(())
}

/// Whether the split `id` depends on the device's processor, screen or languages, so that a player's files can be a sound
/// version with others than Google Play offers bmac: `config.xxhdpi`, or `install_pack.config.xxhdpi` for a module's own.
fn is_device_split(id: &str) -> bool {
    id.starts_with("config.") || id.contains(".config.")
}

/// The most a version code can be: Android has it as a signed 32-bit number.
const MAX_VERSION_CODE: u32 = i32::MAX as u32;

/// What a first look at the APK files gives: enough to ask Google Play, and to see later that they are the same files.
struct Picked {
    /// The base APK's manifest.
    base: ApkInfo,
    /// The split names in the other manifests.
    splits: HashSet<String>,
    /// One for each file, in order.
    stamps: Vec<Stamp>,
}

impl Picked {
    /// Refuses only what leaves no version to ask Google Play about; the extraction checks the rest.
    fn look<P: AsRef<Path>>(apks: &[P]) -> Result<Self, ApkImportError> {
        if apks.is_empty() {
            return Err(ExtractError::NoApks.into());
        }
        let mut stamps = Vec::with_capacity(apks.len());
        let mut base = None;
        let mut splits = HashSet::new();
        for (apk, path) in apks.iter().enumerate() {
            let not_opened = |error| ExtractError::Open { apk, error };
            let file = OpenOptions::new()
                .read(true)
                // Does not wait on a pipe.
                .custom_flags(OFlags::NONBLOCK.bits() as i32)
                .open(path)
                .map_err(not_opened)?;
            let meta = file.metadata().map_err(not_opened)?;
            if !meta.is_file() {
                return Err(not_opened(io::Error::other("it is not a file")).into());
            }
            let info = apk::read_info_from(BufReader::new(file))
                .map_err(|error| ExtractError::Manifest { apk, error })?;
            stamps.push(Stamp::from(&meta));
            if let Some(split) = info.split() {
                splits.insert(split.to_owned());
            } else if base.replace(info).is_some() {
                return Err(ExtractError::SeveralBases.into());
            }
        }
        let base = base.ok_or(ExtractError::NoBase)?;
        if base.package() != PACKAGE {
            return Err(ApkImportError::OtherApp {
                package: base.package().to_owned(),
            });
        }
        let version_code = base.version_code();
        if !(1..=MAX_VERSION_CODE).contains(&version_code) {
            return Err(ApkImportError::BadVersionCode { version_code });
        }
        Ok(Self {
            base,
            splits,
            stamps,
        })
    }

    /// Refuses files that lack a split `plan` has for every device. A missing arm64 split, which is one of those that
    /// depend on the device, is left to the extraction, as a base APK can hold the game library itself.
    fn has_every_common_split(&self, plan: &Plan) -> Result<(), ApkImportError> {
        let missing = plan.splits().iter().find_map(|file| {
            let split = file.split_id()?;
            (!is_device_split(split) && !self.splits.contains(split)).then(|| {
                ApkImportError::MissingSplit {
                    split: split.to_owned(),
                    file: file.name().to_owned(),
                }
            })
        });
        missing.map_or(Ok(()), Err)
    }

    fn version_name(&self) -> Result<&str, ApkImportError> {
        let name = self
            .base
            .version_name()
            .ok_or(ExtractError::NoVersionName)?;
        if !install::plain_name(name) {
            return Err(ImportError::from(NotAVersion::BadVersionName).into());
        }
        Ok(name)
    }

    /// Whether the files at `apks` are still the ones that were looked at, and as they were.
    fn is_unchanged<P: AsRef<Path>>(&self, apks: &[P]) -> bool {
        apks.iter().zip(&self.stamps).all(|(path, stamp)| {
            fs::metadata(path).is_ok_and(|meta| meta.is_file() && Stamp::from(&meta) == *stamp)
        })
    }
}

/// Why APK files were not imported. Nothing of the import is left in the versions folder. Names an APK by its place in
/// the list and holds no path, URL, cookie or token.
#[derive(Debug)]
pub enum ApkImportError {
    /// The files are no game version bmac can use, with [`ExtractError::NoGameLibrary`] for a missing arm64 split. Never
    /// a failure to write.
    Apks(ExtractError),
    /// The base APK is not [`PACKAGE`], the only app bmac asks Google Play about. It passed the manifest reader's
    /// character check.
    OtherApp { package: String },
    /// The base APK's version code is 0 or more than Android allows, so Google Play was not asked.
    BadVersionCode { version_code: u32 },
    /// Google Play did not confirm that the signed-in account may download this version. Nothing was written.
    Licence(DeliveryError),
    /// Google Play offers this version with the split `split`, not one that depends on the device, and no APK names it in
    /// its manifest. `file` is what a download calls it. Both passed the delivery reader's character check. Nothing was
    /// written.
    MissingSplit { split: String, file: String },
    /// What an imported folder can fail with too: the version is installed or its name is no plain one, an APK changed or
    /// is in bmac's versions folder, or that folder is in use, a link, full or cannot be written to.
    Import(ImportError),
}

impl ApkImportError {
    /// `limits` are those the extraction had, whose total is the free disk space where that is less than the default.
    pub(super) fn from_extraction(error: ExtractError, limits: &Limits) -> Self {
        match error {
            ExtractError::Write(error) => ImportError::Write(error).into(),
            ExtractError::TooLarge { .. }
                if limits.max_total_bytes < Limits::default().max_total_bytes =>
            {
                ImportError::Write(io::ErrorKind::StorageFull.into()).into()
            }
            error => Self::Apks(error),
        }
    }
}

impl From<ExtractError> for ApkImportError {
    fn from(error: ExtractError) -> Self {
        Self::Apks(error)
    }
}

impl From<ImportError> for ApkImportError {
    fn from(error: ImportError) -> Self {
        Self::Import(error)
    }
}

impl fmt::Display for ApkImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Apks(ExtractError::NoGameLibrary) => write!(
                f,
                "the APKs have no {GAME_LIBRARY}; add the arm64-v8a split APK of the same version"
            ),
            Self::Apks(error) => write!(f, "{error}"),
            Self::OtherApp { package } => write!(
                f,
                "the base APK's package is {package}; bmac imports APKs of {PACKAGE} only"
            ),
            Self::BadVersionCode { version_code } => write!(
                f,
                "the base APK's versionCode {version_code} is not one an app can have"
            ),
            Self::Licence(error) => licence_message(error, f),
            Self::MissingSplit { split, file } => write!(
                f,
                "Google Play delivers this version with the split {split}, but none of the APKs has that split name in \
                 its manifest; add that APK, called {file} in a download"
            ),
            Self::Import(ImportError::Changed) => {
                f.write_str("an APK changed while it was being imported; try again once nothing else uses it")
            }
            Self::Import(ImportError::Overlaps) => {
                f.write_str("an APK is in bmac's versions folder, which bmac cleans up; move it elsewhere first")
            }
            Self::Import(error) => write!(f, "{error}"),
        }
    }
}

/// Tells apart what the player can do about it, and whether it was Google Play or this Mac that gave no answer.
fn licence_message(error: &DeliveryError, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let play = match error {
        DeliveryError::Setup(error) | DeliveryError::Request(error) => Some(error),
        DeliveryError::NotOffered { .. } | DeliveryError::BadPlan(_) => None,
    };
    match play {
        // Google Play answers 401 to a sign-in it no longer takes.
        Some(
            PlayError::NotSignedIn
            | PlayError::NoEmail
            | PlayError::NotCheckedIn
            | PlayError::ServiceToken(AuthError::Refused(_))
            | PlayError::Http(HttpError::Status(401)),
        ) => write!(
            f,
            "sign in to Google first: bmac imports APKs only once Google Play confirms that the signed-in account may \
             download their version ({error})"
        ),
        Some(
            PlayError::Http(
                HttpError::Connect | HttpError::Timeout | HttpError::Tls | HttpError::Io(_),
            )
            | PlayError::ServiceToken(AuthError::Http(
                HttpError::Connect | HttpError::Timeout | HttpError::Tls | HttpError::Io(_),
            )),
        ) => write!(
            f,
            "no connection to Google Play, which has to confirm that the signed-in account may download this version \
             ({error})"
        ),
        Some(PlayError::Store(error) | PlayError::ServiceToken(AuthError::Store(error))) => {
            write!(
                f,
                "bmac could not read or save its Google sign-in, so it could not check with Google Play that the \
                 account may download this version: {error}"
            )
        }
        Some(PlayError::TermsNotAccepted) => write!(f, "{error}"),
        None if matches!(error, DeliveryError::NotOffered { .. }) => write!(f, "{error}"),
        _ => write!(
            f,
            "Google Play did not confirm that the signed-in account may download this version: {error}"
        ),
    }
}

impl std::error::Error for ApkImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Apks(error) => Some(error),
            Self::OtherApp { .. } | Self::BadVersionCode { .. } | Self::MissingSplit { .. } => None,
            Self::Licence(error) => Some(error),
            Self::Import(error) => Some(error),
        }
    }
}
