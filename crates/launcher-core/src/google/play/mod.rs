//! Google Play's device setup (R4 to R6 in `docs/upstream/google-play.md`): `userSettings`, `toc`, then
//! `uploadDeviceConfig` and a second `toc` only when Google asks (ADR-006 decision 9). Setup reads whether Google
//! asks for its terms to be accepted and never accepts them. Only [`accept_shown_terms`] sends `acceptTos` (R7):
//! only for the terms the user was shown, and with a [`TermsConsent`], which only a user's explicit action creates
//! (ADR-002, ADR-006). Google's `toc` keeps sending the terms after they were accepted, so once `acceptTos`
//! succeeds the store keeps a hash of them ([`Key::AcceptedTerms`]), and those exact terms count as accepted.
//!
//! [`PlayError`] never holds a token, id, e-mail or URL.

pub mod delivery;
#[cfg(test)]
mod tests;

use std::fmt;
use std::fmt::Write as _;

use prost::Message;
use sha2::{Digest, Sha256};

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
    /// Accepted already, or not asked for. Terms whose hash the store holds as [`Key::AcceptedTerms`] count as
    /// accepted, though Google still sends them.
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
                let text: String = content
                    .replace("\r\n", "\n")
                    .chars()
                    .map(|c| match c {
                        '\r' | '\u{85}' | '\u{2028}' | '\u{2029}' => '\n',
                        '\t' => ' ',
                        c => c,
                    })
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

/// The user's explicit request to accept the Google Play terms they were shown. It has no public field and no
/// `Default`, `Clone`, `Copy` or `Deserialize`, so no code path can make one or keep one for later;
/// [`accept_shown_terms`] takes it by value.
pub struct TermsConsent(());

impl TermsConsent {
    /// Call only from a user's explicit action: `bmac google terms --accept`, or the Accept button of the terms
    /// screen. Never from setup, download, retry or error handling.
    pub fn from_user_action() -> Self {
        Self(())
    }
}

/// The terms Google asks for now, read by a fresh setup. Holds the token to accept them in memory only.
pub(crate) struct Terms<'a> {
    session: Session<'a>,
    toc: Toc,
}

impl Terms<'_> {
    pub fn state(&self) -> &TermsState {
        &self.toc.terms
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceptance {
    Accepted,
    /// Google asked for no terms, so nothing was sent.
    NothingToAccept,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayError {
    NotSignedIn,
    /// Google asks for its terms to be accepted, and only the user can accept them.
    TermsNotAccepted,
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
    /// Google asks for terms other than the ones the user was shown, so nothing was sent.
    TermsChanged,
}

impl PlayError {
    /// The text after the step that failed.
    fn reason(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TermsNotAccepted => f.write_str("Google asks for its terms to be accepted"),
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
            Self::TermsChanged => {
                f.write_str("Google asks for other terms than the ones shown, so nothing was sent")
            }
        }
    }
}

impl fmt::Display for PlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::TermsNotAccepted {
            return f.write_str(
                "Google Play terms not accepted: run \"bmac google terms\" to read them",
            );
        }
        f.write_str("Google Play setup failed: ")?;
        self.reason(f)
    }
}

impl std::error::Error for PlayError {}

/// Why the `acceptTos` request failed, worded apart from setup failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptError(pub PlayError);

impl fmt::Display for AcceptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("accepting the Google Play terms failed: ")?;
        self.0.reason(f)
    }
}

impl std::error::Error for AcceptError {}

impl From<PlayError> for AcceptError {
    fn from(error: PlayError) -> Self {
        Self(error)
    }
}

/// Runs Play's device setup for the checked-in device, stores the toc cookie and device config token, and returns
/// the terms state of the last `toc`.
pub fn setup(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
) -> Result<TermsState, PlayError> {
    Ok(terms(http, google, store)?.toc.terms)
}

/// Runs [`setup`] and keeps its last `toc`, the one whose token accepts its terms. Terms the user accepted already,
/// byte for byte, are [`TermsState::NotRequired`].
pub(crate) fn terms<'a>(
    http: &'a Http,
    google: &Google,
    store: &'a dyn TokenStore,
) -> Result<Terms<'a>, PlayError> {
    let mut session = Session::open(http, google, store)?;
    session.send(Request::UserSettings)?;
    let mut toc = session.toc()?;
    if toc.requires_upload_device_config {
        session.upload_device_config()?;
        toc = session.toc()?;
    }
    if let TermsState::Required { content, .. } = &toc.terms {
        let accepted = store.get(Key::AcceptedTerms).map_err(PlayError::Store)?;
        if accepted.is_some_and(|hash| hash.expose() == terms_hash(content)) {
            toc.terms = TermsState::NotRequired;
            toc.tos_token = None;
        }
    }
    Ok(Terms { session, toc })
}

/// The [`Key::AcceptedTerms`] value for `content`: SHA-256 of its raw bytes, in lowercase hex.
fn terms_hash(content: &str) -> String {
    Sha256::digest(content.as_bytes())
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Reads the terms with a fresh setup and accepts them only when they are byte for byte `shown`: the raw `content`
/// of the [`TermsState`] the user was shown, not its printed form. `consent` is called only then, so a consent is
/// made only for the terms the user saw. Other terms fail with [`PlayError::TermsChanged`] and send nothing.
///
/// Once Google confirms the acceptance, stores the hash of the accepted terms as [`Key::AcceptedTerms`]. Nothing
/// else writes that item, so terms count as accepted only after a consent and a successful `acceptTos`.
pub fn accept_shown_terms(
    http: &Http,
    google: &Google,
    store: &dyn TokenStore,
    shown: &str,
    consent: impl FnOnce() -> TermsConsent,
) -> Result<Acceptance, AcceptError> {
    let terms = terms(http, google, store)?;
    let accepted = match terms.state() {
        TermsState::NotRequired => return Ok(Acceptance::NothingToAccept),
        TermsState::Required { content, .. } if content != shown => {
            return Err(AcceptError(PlayError::TermsChanged));
        }
        TermsState::Required { content, .. } => terms_hash(content),
    };
    let acceptance = accept_terms(terms, consent())?;
    if acceptance == Acceptance::Accepted {
        store
            .set(Key::AcceptedTerms, &Secret::new(accepted))
            .map_err(PlayError::Store)?;
    }
    Ok(acceptance)
}

/// Accepts the terms `terms` holds with their fresh token, always with marketing e-mails off. Sent once: a 401 is
/// not retried, so one consent sends at most one `acceptTos`.
fn accept_terms(terms: Terms<'_>, consent: TermsConsent) -> Result<Acceptance, AcceptError> {
    let TermsConsent(()) = consent;
    let Terms { session, toc } = terms;
    let token = match (&toc.terms, toc.tos_token) {
        (TermsState::Required { .. }, Some(token)) => token,
        _ => return Ok(Acceptance::NothingToAccept),
    };
    let answer = session
        .call(&Request::AcceptTos(token))
        .map_err(PlayError::Http);
    answer
        .and_then(parse)?
        .payload
        .and_then(|payload| payload.accept_tos_response)
        .map(|_| Acceptance::Accepted)
        .ok_or(AcceptError(PlayError::Missing("terms acceptance")))
}

/// Runs setup and fails with [`PlayError::TermsNotAccepted`] while Google asks for terms, as every Play call after
/// setup does first. Never accepts them.
pub fn ready(http: &Http, google: &Google, store: &dyn TokenStore) -> Result<(), PlayError> {
    ready_session(http, google, store).map(|_| ())
}

/// [`ready`], keeping its session for the Play call that follows.
fn ready_session<'a>(
    http: &'a Http,
    google: &Google,
    store: &'a dyn TokenStore,
) -> Result<Session<'a>, PlayError> {
    let Terms { session, toc } = terms(http, google, store)?;
    match toc.terms {
        TermsState::NotRequired => Ok(session),
        TermsState::Required { .. } => Err(PlayError::TermsNotAccepted),
    }
}

enum Request {
    UserSettings,
    Toc,
    UploadDeviceConfig(Vec<u8>),
    AcceptTos(Secret),
    /// The version code of [`delivery::PACKAGE`].
    Delivery(u64),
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
            Request::UserSettings => ("userSettings".to_owned(), false),
            Request::Toc => ("toc".to_owned(), true),
            Request::UploadDeviceConfig(_) => ("uploadDeviceConfig".to_owned(), true),
            Request::AcceptTos(_) => ("acceptTos".to_owned(), false),
            // The query upstream sends, [gpa] lib/playapi/api.cpp:199-216; neither value needs escaping.
            Request::Delivery(code) => (
                format!(
                    "delivery?doc={}&ot=1&vc={code}&fdcf=1&fdcf=2",
                    delivery::PACKAGE
                ),
                false,
            ),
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
        if let Request::UploadDeviceConfig(_) = request {
            headers.push(("content-type", "application/x-protobuf"));
        }
        let url = format!("{}{path}", self.base);
        let user_agent = device::finsky_user_agent();
        let post = |body| {
            self.http.post(&Post {
                url: &url,
                user_agent: &user_agent,
                headers: &headers,
                body,
                limit: ANSWER_LIMIT,
                allow_http: self.allow_http,
            })
        };
        match request {
            Request::AcceptTos(token) => {
                post(Body::Form(&[("toscme", "false"), ("tost", token.expose())]))
            }
            Request::UploadDeviceConfig(body) => post(Body::Bytes(body)),
            Request::UserSettings | Request::Toc | Request::Delivery(_) => self.http.get(&Get {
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
                | '\u{00ad}'
                | '\u{034f}'
                | '\u{180e}'
                | '\u{3164}'
                | '\u{206a}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{e0000}'..='\u{e007f}'
                | '\u{e0100}'..='\u{e01ef}'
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
    if answer.status != 200 {
        let message = ResponseWrapper::decode(answer.body.as_slice())
            .ok()
            .and_then(|wrapper| wrapper.commands?.display_error_message)
            .map(|message| shown(&message))
            .filter(|message| !message.is_empty());
        return Err(message.map_or(
            PlayError::Http(HttpError::Status(answer.status)),
            PlayError::Refused,
        ));
    }
    ResponseWrapper::decode(answer.body.as_slice()).map_err(|_| PlayError::Unreadable)
}
