//! Google Play's device setup (R4 to R6 in `docs/upstream/google-play.md`): `userSettings`, `toc`, then
//! `uploadDeviceConfig` and a second `toc` only when Google asks (ADR-006 decision 9). It reads whether Google asks
//! for its terms to be accepted and never accepts them: that takes an explicit user step (ADR-002).
//!
//! [`PlayError`] never holds a token, id, e-mail or URL.

#[cfg(test)]
mod tests;

use std::fmt;

use prost::Message;

use crate::endpoints::Google;
use crate::google::auth::{Account, AuthError, Client, Service};
use crate::google::device::{self, ConfigFor};
use crate::google::proto::play::{
    DataServiceSubscriber, ResponseWrapper, ShortDescription, TocResponse,
    UploadDeviceConfigRequest,
};
use crate::http::{Answer, Body, Get, Http, HttpError, Post};
use crate::keychain::{self, Key, Secret, TokenStore};

/// Setup answers are a few kilobytes; the terms text is the largest part.
const ANSWER_LIMIT: u64 = 1024 * 1024;
/// The most characters of Google's `displayErrorMessage` bmac shows.
const MESSAGE_LIMIT: usize = 200;
/// `EncodedTargets{version=1}` with no experiment targets, the value upstream sends before it knows any.
const ENCODED_TARGETS: &str = "CAE=";

/// Whether Google asks for the Google Play terms to be accepted, from the last `toc` answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermsState {
    /// Accepted already, or not asked for.
    NotRequired,
    /// `content` is as Google sent it and may be HTML; the caller renders it safely.
    Required {
        content: String,
        marketing_checkbox_text: Option<String>,
    },
}

/// The line `bmac google setup` prints, followed by the terms text when Google asks, with its line breaks kept
/// and every [`hidden`] character dropped. Never the token.
impl fmt::Display for TermsState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRequired => f.write_str("terms: accepted or not required"),
            Self::Required { content, .. } => {
                let lines = content.replace("\r\n", "\n").replace('\r', "\n");
                let text: String = lines
                    .chars()
                    .map(|c| if c == '\t' { ' ' } else { c })
                    .filter(|&c| c == '\n' || !hidden(c))
                    .collect();
                write!(
                    f,
                    "terms: Google asks you to accept the Google Play terms\n{text}"
                )
            }
        }
    }
}

/// One `toc` answer.
#[derive(Debug)]
pub struct Toc {
    pub terms: TermsState,
    /// For the accept step, which fetches a fresh `toc` for it; never stored (ADR-006 decision 9).
    pub tos_token: Option<Secret>,
    requires_upload_device_config: bool,
    cookie: Option<Secret>,
}

impl From<TocResponse> for Toc {
    /// Terms count as asked for only when both the text and the token are present, as upstream decides.
    fn from(toc: TocResponse) -> Self {
        let non_empty = |text: Option<String>| text.filter(|text| !text.is_empty());
        let tos_token = non_empty(toc.tos_token).map(Secret::new);
        let terms = match (non_empty(toc.tos_content), &tos_token) {
            (Some(content), Some(_)) => TermsState::Required {
                content,
                marketing_checkbox_text: non_empty(toc.tos_checkbox_text_marketing_emails),
            },
            _ => TermsState::NotRequired,
        };
        Self {
            terms,
            tos_token,
            requires_upload_device_config: toc.requires_upload_device_config == Some(true),
            cookie: non_empty(toc.cookie).map(Secret::new),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayError {
    NotSignedIn,
    /// An account token is stored without its e-mail.
    NoEmail,
    /// No android id is stored: the device has not been checked in.
    NotCheckedIn,
    /// The `androidmarket` service token could not be fetched.
    ServiceToken(AuthError),
    /// Includes any answer other than HTTP 200 that carries no message from Google.
    Http(HttpError),
    /// Google's `displayErrorMessage`, a text meant for the user. Untrusted: cleaned before it is kept, and never
    /// formatted with anything of bmac's.
    Refused(String),
    /// The answer is not a `ResponseWrapper`.
    Unreadable,
    /// The answer lacks this part.
    Missing(&'static str),
    Store(keychain::Error),
}

impl fmt::Display for PlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Google Play setup failed: ")?;
        match self {
            Self::NotSignedIn => f.write_str("not signed in"),
            Self::NoEmail => {
                f.write_str("the stored Google account has no e-mail; sign out and sign in again")
            }
            Self::NotCheckedIn => f.write_str("the device is not checked in"),
            Self::ServiceToken(error) => write!(f, "{error}"),
            Self::Http(error) => write!(f, "{error}"),
            Self::Refused(message) => write!(f, "Google says: {message}"),
            Self::Unreadable => f.write_str("Google's answer is unreadable"),
            Self::Missing(part) => write!(f, "Google's answer has no {part}"),
            Self::Store(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for PlayError {}

/// Runs Play's device setup for the checked-in device, stores the toc cookie and device config token, and returns
/// the terms state of the last `toc`.
pub fn setup(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
) -> Result<TermsState, PlayError> {
    let mut session = Session::open(http, google, store)?;
    session.send(Request::UserSettings)?;
    let mut toc = session.toc()?;
    if toc.requires_upload_device_config {
        session.upload_device_config()?;
        toc = session.toc()?;
    }
    Ok(toc.terms)
}

enum Request {
    UserSettings,
    Toc,
    UploadDeviceConfig(Vec<u8>),
}

/// What every Play request needs. No `Debug`: it holds tokens and ids.
struct Session<'a> {
    http: &'a Http,
    auth: Client<'a>,
    store: &'a dyn TokenStore,
    base: String,
    allow_http: bool,
    account: Account,
    service_token: Secret,
    android_id: Secret,
    consistency_token: Option<Secret>,
    toc_cookie: Option<Secret>,
    device_config_token: Option<Secret>,
    language: String,
}

impl<'a> Session<'a> {
    fn open(http: &'a Http, google: &Google, store: &'a dyn TokenStore) -> Result<Self, PlayError> {
        let get = |key| store.get(key).map_err(PlayError::Store);
        let token = get(Key::AccountToken)?.ok_or(PlayError::NotSignedIn)?;
        let email = get(Key::Email)?.ok_or(PlayError::NoEmail)?;
        let android_id = get(Key::AndroidId)?.ok_or(PlayError::NotCheckedIn)?;
        let account = Account {
            email: email.expose().to_owned(),
            token,
        };
        let auth = Client::new(http, google);
        let service_token = auth
            .service_token(&account, Service::AndroidMarket)
            .map_err(PlayError::ServiceToken)?
            .auth;
        let locale = device::checkin_request().locale.unwrap_or_default();
        Ok(Self {
            http,
            auth,
            store,
            base: format!("{}/fdfe/", google.base),
            allow_http: google.allows_http(),
            account,
            service_token,
            android_id,
            consistency_token: get(Key::CheckinConsistencyToken)?,
            toc_cookie: get(Key::TocCookie)?,
            device_config_token: get(Key::DeviceConfigToken)?,
            language: locale.replace('_', "-"),
        })
    }

    /// GET `toc`, keeping the cookie it returns.
    fn toc(&mut self) -> Result<Toc, PlayError> {
        let toc: Toc = self
            .send(Request::Toc)?
            .payload
            .and_then(|payload| payload.toc_response)
            .ok_or(PlayError::Missing("toc answer"))?
            .into();
        if let Some(cookie) = &toc.cookie {
            self.store
                .set(Key::TocCookie, cookie)
                .map_err(PlayError::Store)?;
            self.toc_cookie = Some(cookie.clone());
        }
        Ok(toc)
    }

    fn upload_device_config(&mut self) -> Result<(), PlayError> {
        let body = upload_request().encode_to_vec();
        let token = self
            .send(Request::UploadDeviceConfig(body))?
            .payload
            .and_then(|payload| payload.upload_device_config_response)
            .and_then(|answer| answer.upload_device_config_token)
            .filter(|token| !token.is_empty())
            .map(Secret::new)
            .ok_or(PlayError::Missing("device config token"))?;
        self.store
            .set(Key::DeviceConfigToken, &token)
            .map_err(PlayError::Store)?;
        self.device_config_token = Some(token);
        Ok(())
    }

    /// Sends `request`; on HTTP 401 fetches one new service token and retries once (ADR-006 decision 9).
    fn send(&mut self, request: Request) -> Result<ResponseWrapper, PlayError> {
        let mut answer = self.call(&request)?;
        if answer.status == 401 {
            self.service_token = self
                .auth
                .service_token(&self.account, Service::AndroidMarket)
                .map_err(PlayError::ServiceToken)?
                .auth;
            answer = self.call(&request)?;
        }
        parse(answer)
    }

    fn call(&self, request: &Request) -> Result<Answer, HttpError> {
        let (path, config_token) = match request {
            Request::UserSettings => ("userSettings", false),
            Request::Toc => ("toc", true),
            Request::UploadDeviceConfig(_) => ("uploadDeviceConfig", true),
        };
        let authorization = format!("GoogleLogin auth={}", self.service_token.expose());
        let mut headers = vec![
            ("authorization", authorization.as_str()),
            ("accept-language", self.language.as_str()),
            ("x-dfe-device-id", self.android_id.expose()),
            ("x-dfe-network-type", "4"),
            ("x-dfe-request-params", "timeoutMs=2500"),
            ("x-dfe-client-id", "am-android-google"),
            ("x-dfe-encoded-targets", ENCODED_TARGETS),
        ];
        if let Some(token) = present(&self.consistency_token) {
            headers.push(("x-dfe-device-checkin-consistency-token", token));
        }
        if let Some(token) = present(&self.device_config_token).filter(|_| config_token) {
            headers.push(("x-dfe-device-config-token", token));
        }
        if let Some(cookie) = present(&self.toc_cookie) {
            headers.push(("x-dfe-cookie", cookie));
        }
        let url = format!("{}{path}", self.base);
        let user_agent = device::finsky_user_agent();
        match request {
            Request::UploadDeviceConfig(body) => {
                headers.push(("content-type", "application/x-protobuf"));
                self.http.post(&Post {
                    url: &url,
                    user_agent: &user_agent,
                    headers: &headers,
                    body: Body::Bytes(body),
                    limit: ANSWER_LIMIT,
                    allow_http: self.allow_http,
                })
            }
            Request::UserSettings | Request::Toc => self.http.get(&Get {
                url: &url,
                user_agent: &user_agent,
                headers: &headers,
                limit: ANSWER_LIMIT,
                allow_http: self.allow_http,
            }),
        }
    }
}

impl From<HttpError> for PlayError {
    fn from(error: HttpError) -> Self {
        Self::Http(error)
    }
}

/// The `uploadDeviceConfig` body upstream sends: the profile, an empty `dataServiceSubscriber`, and a short
/// description taken from the check-in profile's build so the two cannot disagree.
fn upload_request() -> UploadDeviceConfigRequest {
    let build = device::checkin_request()
        .checkin
        .and_then(|checkin| checkin.build)
        .unwrap_or_default();
    UploadDeviceConfigRequest {
        device_configuration: Some(device::device_configuration(ConfigFor::UploadDeviceConfig)),
        data_service_subscriber: Some(DataServiceSubscriber {}),
        short_description: Some(ShortDescription {
            brand: build.carrier,
            fingerprint: build.id,
            user_count: Some(1),
            manufacturer: build.manufacturer,
            security_patch: Some(String::new()),
        }),
    }
}

fn present(value: &Option<Secret>) -> Option<&str> {
    value
        .as_ref()
        .map(Secret::expose)
        .filter(|value| !value.is_empty())
}

/// Control characters, so no terminal escape sequence survives, and the invisible and direction-changing
/// characters that can make printed text read differently from what it is.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061c}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{feff}'
                | '\u{e0000}'..='\u{e007f}'
        )
}

/// Google's message, made safe to print on one line: whitespace runs become one space, [`hidden`] characters are
/// dropped, and the text is cut after [`MESSAGE_LIMIT`] characters.
fn shown(message: &str) -> String {
    let words = message
        .split(char::is_whitespace)
        .map(|word| word.chars().filter(|&c| !hidden(c)).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut shown: String = words.chars().take(MESSAGE_LIMIT).collect();
    if words.chars().count() > MESSAGE_LIMIT {
        shown.push('…');
    }
    shown
}

/// A 200 answer as a `ResponseWrapper`; any other answer as Google's message if it sent one, else its status.
fn parse(answer: Answer) -> Result<ResponseWrapper, PlayError> {
    let wrapper = ResponseWrapper::decode(answer.body.as_slice());
    if answer.status != 200 {
        let message = wrapper
            .ok()
            .and_then(|wrapper| wrapper.commands?.display_error_message)
            .map(|message| shown(&message))
            .filter(|message| !message.is_empty());
        return Err(message.map_or(
            PlayError::Http(HttpError::Status(answer.status)),
            PlayError::Refused,
        ));
    }
    wrapper.map_err(|_| PlayError::Unreadable)
}
