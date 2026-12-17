//! Play's `delivery` call (R8 in `docs/upstream/google-play.md`): the download plan of one game version. An answer
//! with a base download URL is what upstream calls a verified licence (ADR-002 step 4).
//!
//! Download URLs and the download cookie are secrets: they stay in [`Secret`]s, no error holds them, and a plan's
//! `Debug` shows only file names, sizes and split ids.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fmt;

use super::{PlayError, Request, ready_session};
use crate::download::{Digest, NoDigest};
use crate::endpoints::Google;
use crate::google::proto::play::DeliveryResponse;
use crate::http::Http;
use crate::keychain::{Secret, TokenStore};

/// The only package bmac asks Play for.
pub const PACKAGE: &str = "com.mojang.minecraftpe";

/// What to download for one version code. Built only from an answer that offers the base APK.
pub struct Plan {
    version_code: u64,
    base: PlanFile,
    splits: Vec<PlanFile>,
    total_size: u64,
    /// `<name>=<value>` of Play's first download cookie, sent with every file as upstream does.
    cookie: Option<Secret>,
    http_origins: Vec<String>,
}

impl Plan {
    pub fn version_code(&self) -> u64 {
        self.version_code
    }

    /// The base APK first, then the splits in Play's order.
    pub fn files(&self) -> impl Iterator<Item = &PlanFile> {
        std::iter::once(&self.base).chain(&self.splits)
    }

    pub fn splits(&self) -> &[PlanFile] {
        &self.splits
    }

    /// The sum of every file's size; [`build`] refuses a plan whose sum does not fit.
    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    /// The `Cookie` header value for every file of this plan.
    pub fn cookie(&self) -> Option<&Secret> {
        self.cookie.as_ref()
    }

    /// For `download::Download::http_origins`: the Google endpoint override's origin, in debug builds only.
    pub fn http_origins(&self) -> Vec<&str> {
        self.http_origins.iter().map(String::as_str).collect()
    }
}

/// `licensed: yes, 1 base + N splits, <total MB>`, the line `bmac versions check` prints.
impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let splits = self.splits.len();
        let noun = if splits == 1 { "split" } else { "splits" };
        let megabytes = self.total_size() as f64 / 1_000_000.0;
        write!(
            f,
            "licensed: yes, 1 base + {splits} {noun}, {megabytes:.1} MB"
        )
    }
}

impl fmt::Debug for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Plan")
            .field("version_code", &self.version_code)
            .field("base", &self.base)
            .field("splits", &self.splits)
            .finish_non_exhaustive()
    }
}

/// One APK of a [`Plan`].
pub struct PlanFile {
    name: String,
    split_id: Option<String>,
    size: u64,
    url: Secret,
    digest: Result<Digest, NoDigest>,
}

impl PlanFile {
    /// `base.apk`, or `split_<id>.apk`; safe as a file name.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn split_id(&self) -> Option<&str> {
        self.split_id.as_deref()
    }

    /// `downloadSize`, the exact size of the file at [`PlanFile::url`].
    pub fn size(&self) -> u64 {
        self.size
    }

    /// `downloadUrl`, never the gzipped URL (ADR-006 decision 9).
    pub fn url(&self) -> &Secret {
        &self.url
    }

    /// The hash to check (ADR-006 decision 8), or why Play's fields gave none.
    pub fn digest(&self) -> Result<&Digest, &NoDigest> {
        self.digest.as_ref()
    }
}

impl fmt::Debug for PlanFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlanFile")
            .field("name", &self.name)
            .field("split_id", &self.split_id)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliveryError {
    /// Setup failed, or Google asks for terms the user has not accepted.
    Setup(PlayError),
    /// The `delivery` request failed.
    Request(PlayError),
    /// The answer has no base download URL: the account does not own the game, or Play does not offer this
    /// version to it. `status` as Play sent it.
    NotOffered { status: Option<i32> },
    /// The answer offers the game, but this part of it is unusable.
    BadPlan(&'static str),
}

impl fmt::Display for DeliveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setup(error) => write!(f, "{error}"),
            Self::Request(error) => {
                f.write_str("asking Google Play for the download failed: ")?;
                error.reason(f)
            }
            Self::NotOffered { status } => {
                f.write_str(
                    "Google Play offers no download of this version to this account: \
                     the account does not own the game, or this version is not offered to it",
                )?;
                match status {
                    Some(status) => write!(f, " (status {status})"),
                    None => Ok(()),
                }
            }
            Self::BadPlan(part) => write!(f, "Google Play's download plan is unusable: {part}"),
        }
    }
}

impl std::error::Error for DeliveryError {}

/// Runs setup, refuses while Google asks for terms (never accepting them), then asks Play for the plan of
/// `version_code` of [`PACKAGE`].
pub fn plan(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
    version_code: u64,
) -> Result<Plan, DeliveryError> {
    let mut session = ready_session(http, google, store).map_err(DeliveryError::Setup)?;
    let answer = session
        .send(Request::Delivery(version_code))
        .map_err(DeliveryError::Request)?;
    let response = answer
        .payload
        .and_then(|payload| payload.delivery_response)
        .unwrap_or_default();
    let http_origins = if google.allows_http() {
        vec![google.base.clone()]
    } else {
        Vec::new()
    };
    build(response, version_code, http_origins)
}

fn build(
    response: DeliveryResponse,
    version_code: u64,
    http_origins: Vec<String>,
) -> Result<Plan, DeliveryError> {
    let not_offered = DeliveryError::NotOffered {
        status: response.status,
    };
    let data = response
        .app_delivery_data
        .filter(|data| {
            data.download_url
                .as_deref()
                .is_some_and(|url| !url.is_empty())
        })
        .ok_or(not_offered)?;
    let base = PlanFile::new(
        None,
        data.download_size,
        data.download_url,
        data.sha256,
        data.signature,
    )?;
    // Lowercased, because ids that differ only in case name the same file on a case-insensitive APFS volume.
    let mut ids = HashSet::new();
    let splits = data
        .split_delivery_data
        .into_iter()
        .map(|split| {
            let id = split
                .id
                .filter(|id| plain_name(id) && ids.insert(id.to_ascii_lowercase()))
                .ok_or(DeliveryError::BadPlan(
                    "a split id is missing, repeated or not a plain name",
                ))?;
            PlanFile::new(
                Some(id),
                split.download_size,
                split.download_url,
                split.sha256,
                split.signature,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let total_size = splits
        .iter()
        .try_fold(base.size, |total, split| total.checked_add(split.size))
        .ok_or(DeliveryError::BadPlan("the files' total size is too large"))?;
    // A control character, CR and LF above all, would let Google's answer add or break a request header.
    let cookie = data
        .download_auth_cookie
        .into_iter()
        .next()
        .map(|cookie| {
            let name = cookie.name.unwrap_or_default();
            let value = cookie.value.unwrap_or_default();
            if name.chars().chain(value.chars()).any(char::is_control) {
                return Err(DeliveryError::BadPlan(
                    "the download cookie has a control character",
                ));
            }
            Ok(Secret::new(format!("{name}={value}")))
        })
        .transpose()?;
    Ok(Plan {
        version_code,
        base,
        splits,
        total_size,
        cookie,
        http_origins,
    })
}

impl PlanFile {
    fn new(
        split_id: Option<String>,
        size: Option<i64>,
        url: Option<String>,
        sha256: Option<String>,
        signature: Option<String>,
    ) -> Result<Self, DeliveryError> {
        let url = url
            .filter(|url| !url.is_empty())
            .ok_or(DeliveryError::BadPlan("a file has no download URL"))?;
        let size = size
            .and_then(|size| u64::try_from(size).ok())
            .filter(|&size| size > 0)
            .ok_or(DeliveryError::BadPlan("a file has no size"))?;
        let name = match &split_id {
            None => "base.apk".to_owned(),
            Some(id) => format!("split_{id}.apk"),
        };
        Ok(Self {
            name,
            split_id,
            size,
            url: Secret::new(url),
            digest: Digest::from_play(sha256.as_deref(), signature.as_deref()),
        })
    }
}

/// Split ids become file names, so only `^[0-9A-Za-z][0-9A-Za-z._-]{0,63}$` is accepted, as in `config.arm64_v8a`.
fn plain_name(id: &str) -> bool {
    id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}
