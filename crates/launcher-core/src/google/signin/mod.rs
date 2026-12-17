//! The Google sign-in window's rules (ADR-007): which navigations it allows, which cookie ends it, how long it
//! waits, and what the UI is told. The window itself is Tauri's; this module holds no webview and logs nothing.

use std::time::Duration;

use serde::Serialize;

pub use crate::endpoints::SignInPage;
use crate::endpoints::origin;
use crate::google::auth::AuthError;
use crate::keychain::{self, Key, Secret, TokenStore};

#[cfg(test)]
mod tests;

/// The window label. No capability names it, so the Google page can call no bmac command (ADR-007 decision 4).
pub const WINDOW_LABEL: &str = "google-sign-in";

/// Long enough for typing, two-step codes and the terms page; confirmed by Nasir (ADR-007 decision 5). A page
/// that fails to load sends no event, so this is also the network-error path.
pub const TIMEOUT: Duration = Duration::from_secs(10 * 60);

pub const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Google's page calls these three functions, which Android's setup wizard provides. They do nothing and keep no
/// argument: bmac shows the window at once and takes the e-mail from the token exchange (ADR-007 decision 3).
pub const MM_STUB: &str = "window.mm = { showView: function () {}, setAccountIdentifier: function () {}, log: function () {} };";

const TOKEN_COOKIE: &str = "oauth_token";

/// One cookie from the window's store, borrowed so the caller's list can be dropped right after the pick.
#[derive(Debug, Clone, Copy)]
pub struct Cookie<'a> {
    pub name: &'a str,
    pub domain: Option<&'a str>,
    pub value: &'a str,
}

/// The first non-empty `oauth_token` whose domain matches `host`, the sign-in page's host.
pub fn pick_token<'a>(cookies: impl IntoIterator<Item = Cookie<'a>>, host: &str) -> Option<Secret> {
    cookies
        .into_iter()
        .find(|cookie| {
            cookie.name == TOKEN_COOKIE
                && !cookie.value.is_empty()
                && cookie
                    .domain
                    .is_some_and(|domain| domain_matches(domain, host))
        })
        .map(|cookie| Secret::new(cookie.value))
}

/// The host itself, or `google.com` for a host under it on a dot boundary. No other parent domain, so never a
/// public suffix.
fn domain_matches(domain: &str, host: &str) -> bool {
    let domain = domain.strip_prefix('.').unwrap_or(domain);
    if domain.eq_ignore_ascii_case(host) {
        return true;
    }
    let host = host.to_ascii_lowercase();
    domain.eq_ignore_ascii_case("google.com") && host.ends_with(".google.com")
}

/// The lower-case host of an absolute `scheme://host/...` URL; an IPv6 host keeps its brackets.
pub fn host(url: &str) -> Option<String> {
    let (_, authority) = origin(url)?;
    let host = match authority.strip_prefix('[') {
        Some(rest) => &authority[..rest.find(']')? + 2],
        None => authority.split(':').next()?,
    };
    (!host.is_empty()).then(|| host.to_owned())
}

impl SignInPage {
    /// https, the `about:` documents sub-frames load, and in debug builds the override page's own origin
    /// (ADR-007 decision 1). Anything else, `data:` and `blob:` included, is cancelled.
    pub fn allows_navigation(&self, url: &str) -> bool {
        if url == "about:blank" || url == "about:srcdoc" {
            return true;
        }
        let Some(target) = origin(url) else {
            return false;
        };
        target.0 == "https" || (self.allows_http() && origin(&self.url) == Some(target))
    }
}

/// What one look at the window found.
#[derive(Debug)]
pub enum Poll {
    /// No token yet, or the cookie store did not answer in time; neither is a cancel.
    Waiting,
    /// The window was destroyed.
    Closed,
    Token(Secret),
}

#[derive(Debug)]
pub enum Outcome {
    Token(Secret),
    Cancelled,
    TimedOut,
}

/// Polls until a token, a closed window or [`TIMEOUT`]. `pause` waits up to the given time and may return early
/// (for example when a page finishes loading), which only brings the next poll forward; `elapsed` is the time
/// since the window opened.
pub fn wait_for_token(
    mut poll: impl FnMut() -> Poll,
    mut pause: impl FnMut(Duration),
    mut elapsed: impl FnMut() -> Duration,
) -> Outcome {
    loop {
        match poll() {
            Poll::Token(token) => return Outcome::Token(token),
            Poll::Closed => return Outcome::Cancelled,
            Poll::Waiting => {}
        }
        let spent = elapsed();
        if spent >= TIMEOUT {
            return Outcome::TimedOut;
        }
        pause(POLL_INTERVAL.min(TIMEOUT - spent));
    }
}

/// What the UI learns about the account: never a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AccountState {
    SignedIn {
        #[serde(skip_serializing_if = "Option::is_none")]
        email: Option<String>,
    },
    SignedOut,
}

/// What the UI learns when sign-in fails: a fixed kind, never Google's text, a URL or a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    Cancelled,
    TimedOut,
    Refused,
    Network,
    Store,
    Window,
}

impl From<&AuthError> for ErrorKind {
    fn from(error: &AuthError) -> Self {
        match error {
            AuthError::Refused(_) | AuthError::Missing(_) => Self::Refused,
            AuthError::Http(_) => Self::Network,
            AuthError::Store(_) => Self::Store,
        }
    }
}

/// Signed in when an account token is stored, with the e-mail stored next to it.
pub fn state(store: &dyn TokenStore) -> Result<AccountState, keychain::Error> {
    if !keychain::signed_in(store)? {
        return Ok(AccountState::SignedOut);
    }
    let email = store
        .get(Key::Email)?
        .map(|email| email.expose().to_owned());
    Ok(AccountState::SignedIn { email })
}

/// Hands a token to `exchange`, normally [`crate::google::sign_in`]; a cancel or timeout calls nothing.
pub fn complete(
    outcome: Outcome,
    exchange: impl FnOnce(&Secret) -> Result<String, AuthError>,
) -> Result<AccountState, ErrorKind> {
    match outcome {
        Outcome::Cancelled => Err(ErrorKind::Cancelled),
        Outcome::TimedOut => Err(ErrorKind::TimedOut),
        Outcome::Token(token) => exchange(&token)
            .map(|email| AccountState::SignedIn { email: Some(email) })
            .map_err(|error| ErrorKind::from(&error)),
    }
}
