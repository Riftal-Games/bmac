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
//! Before Google Play is asked, every file has to carry Minecraft's own signature, by the certificates in
//! [`genuine`](super::genuine). It covers the whole file, and it is what tells that the game is as Mojang made it: a
//! manifest can claim any version code and split.
//!
//! [`extract::extract_opened`] does the rest, with its own refusals and limits. It reads the files the signature was
//! checked on through [`SignedApk`], which gives only bytes that were signed. So what is asked about and what is
//! installed are one thing, whatever happens to the files in between. The extraction is given a temp folder in `versions`
//! as its data folder. The temp folder has the name of an extraction's, so a killed import is cleaned up as one, and the
//! version gets its place as an imported folder does.
//!
//! Another process of the same user can still change the version once it is written, as it can change everything else of
//! that user's.

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Seek};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use rustix::fs::OFlags;

use super::copy::TempDir;
use super::genuine;
use super::source::Stamp;
use super::{ImportError, LOCK_WAIT, NotAVersion, Step, is_in, put_in_place, refuse_link};
use crate::apk::extract::{self, ExtractError, Extracted, GAME_LIBRARY, Limits};
use crate::apk::signature::{SignatureError, SignedApk};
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
/// Refuses the files unless each of them carries Minecraft's own signature. Then asks Google Play whether the account in
/// `store` may download that version, and refuses the import unless it offers it. Never accepts Google Play's terms.
/// Refuses an installed version without asking. The files are only read.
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
    let (picked, files) = Picked::look(apks)?;
    let name = picked.version_name()?;
    install::is_replaceable(&versions.join(name), name).map_err(ImportError::from)?;
    refuse_in_versions(apks, &versions)?;
    // Last of the checks on this Mac, as it reads the files whole.
    let mut signed = picked.check_signatures(files)?;

    let version_code = u64::from(picked.manifests.base.version_code());
    let plan = ask(version_code).map_err(ApkImportError::Licence)?;
    if plan.version_code() != version_code {
        return Err(ApkImportError::Licence(DeliveryError::BadPlan(
            "it is for another version",
        )));
    }
    picked.manifests.has_every_common_split(&plan)?;
    reached(Step::Planned);

    fs::create_dir_all(&versions).map_err(ImportError::Write)?;
    VersionsLock::remove_leftovers_if_free(&versions);
    let temp = TempDir::create(&versions, name).map_err(ImportError::Write)?;
    let limits = install::limits_for(free_space(temp.path()).map_err(ImportError::Write)?);
    let extracted = extract_signed(&mut signed, temp.path(), &limits);
    reached(Step::AllCopied);
    if !picked.is_unchanged(apks) {
        return Err(ImportError::Changed.into());
    }
    let extracted = extracted?;
    reached(Step::Checked);

    put_in_place(&versions, name, lock_wait, reached, |target| {
        fs::rename(&extracted.path, target)
    })?;
    Ok(name.to_owned())
}

/// Extracts what was signed, or nothing: a file that is no longer the one that was checked is [`ImportError::Changed`].
pub(super) fn extract_signed(
    signed: &mut [SignedApk],
    temp: &Path,
    limits: &Limits,
) -> Result<Extracted, ApkImportError> {
    let extracted = extract::extract_opened(signed.iter_mut().map(Ok), temp, limits);
    // Asked before a failure is looked at, as a change is what can make a sound APK unreadable.
    if signed.iter().any(SignedApk::has_changed) {
        return Err(ImportError::Changed.into());
    }
    extracted.map_err(|error| ApkImportError::from_extraction(error, limits))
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

/// What a first look at the APK files gives: enough for the refusals that cost no time, and to see later that they are
/// the same files.
struct Picked {
    manifests: Manifests,
    /// One for each file, in order.
    stamps: Vec<Stamp>,
}

impl Picked {
    /// Returns the open files too. Refuses only what leaves no version to ask Google Play about; the extraction checks
    /// the rest.
    fn look<P: AsRef<Path>>(apks: &[P]) -> Result<(Self, Vec<File>), ApkImportError> {
        if apks.is_empty() {
            return Err(ExtractError::NoApks.into());
        }
        let mut stamps = Vec::with_capacity(apks.len());
        let mut files = Vec::with_capacity(apks.len());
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
            stamps.push(Stamp::from(&meta));
            files.push(file);
        }
        let manifests = Manifests::read(files.iter().map(BufReader::new))?;
        Ok((Self { manifests, stamps }, files))
    }

    /// The files, once each of them is known to be Minecraft's own.
    fn check_signatures(&self, files: Vec<File>) -> Result<Vec<SignedApk>, ApkImportError> {
        let mut signed = Vec::with_capacity(files.len());
        for (apk, file) in files.into_iter().enumerate() {
            match SignedApk::open(file, &genuine::is_minecrafts) {
                Ok(file) => signed.push(file),
                Err(SignatureError::Read(error)) => {
                    return Err(ExtractError::Open { apk, error }.into());
                }
                Err(error) => return Err(ApkImportError::NotGenuine { apk, error }),
            }
        }
        // From here on the signed bytes count, and the first look was at the files as they came.
        match Manifests::read(&mut signed) {
            Ok(manifests) if manifests == self.manifests => Ok(signed),
            _ => Err(ImportError::Changed.into()),
        }
    }

    fn version_name(&self) -> Result<&str, ApkImportError> {
        let base = &self.manifests.base;
        let name = base.version_name().ok_or(ExtractError::NoVersionName)?;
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

/// What the APKs' manifests say they are.
#[derive(PartialEq, Eq)]
struct Manifests {
    base: ApkInfo,
    /// The split names in the other manifests.
    splits: HashSet<String>,
}

impl Manifests {
    fn read<R: Read + Seek>(apks: impl IntoIterator<Item = R>) -> Result<Self, ApkImportError> {
        let mut base = None;
        let mut splits = HashSet::new();
        for (apk, reader) in apks.into_iter().enumerate() {
            let info = apk::read_info_from(reader)
                .map_err(|error| ExtractError::Manifest { apk, error })?;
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
        Ok(Self { base, splits })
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
    /// An APK, numbered from 0, does not carry Minecraft's own signature. Google Play was not asked and nothing was
    /// written. The error is never a failure to read.
    NotGenuine { apk: usize, error: SignatureError },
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
            Self::NotGenuine { apk, error } => write!(
                f,
                "APK {} does not carry Minecraft's own signature, so bmac does not import it: {error}",
                apk + 1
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
            Self::NotGenuine { error, .. } => Some(error),
            Self::Licence(error) => Some(error),
            Self::Import(error) => Some(error),
        }
    }
}
