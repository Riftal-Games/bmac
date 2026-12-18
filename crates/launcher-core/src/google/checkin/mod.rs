//! Android device check-in (R3 in `docs/upstream/google-play.md`): presents bmac's device profile for the
//! signed-in account and keeps the android id, security token and consistency token Google assigns, in the token
//! store only (ADR-006 decision 10).
//!
//! [`CheckinError`] never holds an id, token, e-mail or URL.

#[cfg(test)]
mod tests;

use std::fmt;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::Compression;
use flate2::write::GzEncoder;
use prost::Message;

use crate::endpoints::Google;
use crate::google::auth::{Account, AuthError, Client, Service};
use crate::google::device::{self, PROFILE_VERSION};
use crate::google::proto::{AndroidCheckinRequest, AndroidCheckinResponse, AndroidEventProto};
use crate::http::{Body, Http, HttpError, Post};
use crate::keychain::{self, Key, Secret, TokenStore};

/// A check-in answer is the ids plus Google's settings list, a few kilobytes.
const ANSWER_LIMIT: u64 = 1024 * 1024;
/// How long before the check-in the `event_log_start` event says the log began. Upstream picks 30 s to 5 min at
/// random; ADR-006 accepts a fixed value in that range.
const EVENT_LOG_AGE: Duration = Duration::from_secs(120);

/// Why a check-in failed. Holds fixed categories only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckinError {
    NotSignedIn,
    /// An account token is stored without its e-mail.
    NoEmail,
    /// The `ac2dm` service token check-in sends could not be fetched.
    ServiceToken(AuthError),
    /// Includes any answer other than HTTP 200.
    Http(HttpError),
    /// The answer is not an `AndroidCheckinResponse`.
    Unreadable,
    /// The answer lacks this value.
    Missing(&'static str),
    Store(keychain::Error),
}

impl fmt::Display for CheckinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSignedIn => f.write_str("not signed in"),
            Self::NoEmail => {
                f.write_str("the stored Google account has no e-mail; sign out and sign in again")
            }
            Self::ServiceToken(error) => write!(f, "device check-in failed: {error}"),
            Self::Http(error) => write!(f, "device check-in failed: {error}"),
            Self::Unreadable => {
                f.write_str("device check-in failed: Google's answer is unreadable")
            }
            Self::Missing(field) => {
                write!(f, "device check-in failed: Google's answer has no {field}")
            }
            Self::Store(error) => write!(f, "device check-in failed: {error}"),
        }
    }
}

impl std::error::Error for CheckinError {}

/// Checks the device in for the signed-in account and stores what Google assigns. When the store holds a check-in
/// made with the current profile, its ids go with the request, as Android sends them on every later check-in.
pub fn check_in(http: &Http, google: &Google, store: &dyn TokenStore) -> Result<(), CheckinError> {
    let token = store
        .get(Key::AccountToken)
        .map_err(CheckinError::Store)?
        .ok_or(CheckinError::NotSignedIn)?;
    let email = store
        .get(Key::Email)
        .map_err(CheckinError::Store)?
        .ok_or(CheckinError::NoEmail)?;
    let account = Account {
        email: email.expose().to_owned(),
        token,
    };
    // Upstream fetches a fresh `ac2dm` token for every check-in rather than reusing a cached one.
    let ac2dm = Client::new(http, google)
        .service_token(&account, Service::Ac2dm)
        .map_err(CheckinError::ServiceToken)?
        .auth;
    let previous = Previous::load(store).map_err(CheckinError::Store)?;
    if previous.is_none() {
        // Play issued these for the android id a fresh check-in replaces, and the terms were accepted for it; setup
        // must ask for new ones and the user accept again.
        for key in [Key::DeviceConfigToken, Key::TocCookie, Key::AcceptedTerms] {
            store.delete(key).map_err(CheckinError::Store)?;
        }
    }
    let request = request(&account.email, &ac2dm, previous.as_ref(), SystemTime::now());
    let body = gzip(&request.encode_to_vec());
    let url = format!("{}/checkin", google.base);
    let answer = http
        .post(&Post {
            url: &url,
            user_agent: &device::checkin_user_agent(),
            // This spelling, not Play's `x-protobuf`, is what upstream sends to check-in.
            headers: &[
                ("content-type", "application/x-protobuffer"),
                ("content-encoding", "gzip"),
            ],
            body: Body::Bytes(&body),
            limit: ANSWER_LIMIT,
            allow_http: google.allows_http(),
        })
        .map_err(CheckinError::Http)?;
    if answer.status != 200 {
        return Err(CheckinError::Http(HttpError::Status(answer.status)));
    }
    save(store, parse(&answer.body)?).map_err(CheckinError::Store)
}

/// What an earlier check-in with the current profile left in the store. No `Debug`: it holds the ids.
struct Previous {
    android_id: u64,
    security_token: u64,
    /// Empty when Google sent none; a later check-in sends it either way, as upstream does.
    consistency_token: Secret,
    time_ms: i64,
}

impl Previous {
    /// `None` unless a complete check-in made with [`PROFILE_VERSION`] is stored; the next check-in then starts
    /// fresh, as a changed profile must. Like upstream, a stored time of 0 or none also means a first check-in.
    fn load(store: &dyn TokenStore) -> Result<Option<Self>, keychain::Error> {
        let profile = store.get(Key::Profile)?;
        if profile.as_ref().map(Secret::expose) != Some(PROFILE_VERSION.to_string().as_str()) {
            return Ok(None);
        }
        let time_ms = store
            .get(Key::CheckinTimeMs)?
            .and_then(|time| time.expose().parse().ok())
            .unwrap_or(0);
        if time_ms == 0 {
            return Ok(None);
        }
        let hex = |key| -> Result<Option<u64>, keychain::Error> {
            Ok(store
                .get(key)?
                .and_then(|value| u64::from_str_radix(value.expose(), 16).ok()))
        };
        let (Some(android_id), Some(security_token)) =
            (hex(Key::AndroidId)?, hex(Key::SecurityToken)?)
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            android_id,
            security_token,
            consistency_token: store
                .get(Key::CheckinConsistencyToken)?
                .unwrap_or_else(|| Secret::new("")),
            time_ms,
        }))
    }
}

/// The whole request: the device profile, the account cookies, and either the first check-in's event or what an
/// earlier check-in returned.
fn request(
    email: &str,
    ac2dm: &Secret,
    previous: Option<&Previous>,
    now: SystemTime,
) -> AndroidCheckinRequest {
    let mut request = device::checkin_request();
    request.account_cookie = vec![format!("[{email}]"), ac2dm.expose().to_owned()];
    let checkin = request.checkin.get_or_insert_default();
    match previous {
        None => {
            checkin.last_checkin_msec = Some(0);
            checkin.event = vec![AndroidEventProto {
                tag: Some("event_log_start".into()),
                time_msec: Some(millis(now - EVENT_LOG_AGE)),
            }];
        }
        Some(previous) => {
            checkin.last_checkin_msec = Some(previous.time_ms);
            // The wire type is int64; the id keeps its bits.
            request.id = Some(previous.android_id as i64);
            request.security_token = Some(previous.security_token);
            request.device_data_version_info = Some(previous.consistency_token.expose().to_owned());
        }
    }
    request
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| {
        i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
    })
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(bytes)
        .and_then(|()| encoder.finish())
        .expect("compressing into memory cannot fail")
}

/// The values a check-in answer must carry. `Debug` shows none of them.
struct Answer {
    android_id: u64,
    security_token: u64,
    consistency_token: String,
    time_ms: i64,
}

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Answer(<redacted>)")
    }
}

fn parse(body: &[u8]) -> Result<Answer, CheckinError> {
    let response = AndroidCheckinResponse::decode(body).map_err(|_| CheckinError::Unreadable)?;
    let android_id = response
        .android_id
        .filter(|&id| id != 0)
        .ok_or(CheckinError::Missing("android id"))?;
    let security_token = response
        .security_token
        .ok_or(CheckinError::Missing("security token"))?;
    Ok(Answer {
        android_id,
        security_token,
        consistency_token: response.device_data_version_info.unwrap_or_default(),
        time_ms: response.time_msec.unwrap_or(0),
    })
}

fn save(store: &dyn TokenStore, answer: Answer) -> Result<(), keychain::Error> {
    // The profile item goes last, so a check-in stored only in part is never continued.
    store.delete(Key::Profile)?;
    store.set(
        Key::AndroidId,
        &Secret::new(format!("{:x}", answer.android_id)),
    )?;
    store.set(
        Key::SecurityToken,
        &Secret::new(format!("{:x}", answer.security_token)),
    )?;
    store.set(
        Key::CheckinConsistencyToken,
        &Secret::new(answer.consistency_token),
    )?;
    store.set(Key::CheckinTimeMs, &Secret::new(answer.time_ms.to_string()))?;
    store.set(Key::Profile, &Secret::new(PROFILE_VERSION.to_string()))
}
