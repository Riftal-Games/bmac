//! Google's auth endpoint: the sign-in cookie for an account token (R1), and the account token for short-lived
//! service tokens (R2), as `docs/upstream/google-play.md` records them.
//!
//! [`AuthError`] holds fixed categories only: never a token, e-mail, URL, or the text of Google's `Error=`.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use crate::endpoints::Google;
use crate::http::{Body, Http, HttpError, Post};
use crate::keychain::{self, Key, Secret, TokenStore};

// Every test here talks to a plain-http mock, which only debug builds allow.
#[cfg(all(test, debug_assertions))]
mod tests;

const USER_AGENT: &str = "GoogleAuth/1.4 (desktop DSKTOP); gzip";
/// The `google` certificate hash upstream sends for every call in this flow.
const CLIENT_SIG: &str = "38918a453d07199354f8b19af05ec6562ced5788";
/// Auth answers are a few `key=value` lines.
const ANSWER_LIMIT: u64 = 64 * 1024;
/// Upstream's lifetime for a service token whose answer has no `Expires`. Also the longest bmac keeps one, so a
/// misread `Expires` cannot pin a token for years.
const MAX_LIFETIME: Duration = Duration::from_secs(14 * 24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Service {
    /// For device check-in.
    Ac2dm,
    /// For the Play API.
    AndroidMarket,
}

impl Service {
    /// The `service` and `app` values Google expects.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Service::Ac2dm => ("ac2dm", "com.google.android.gsf"),
            Service::AndroidMarket => ("androidmarket", "com.android.vending"),
        }
    }
}

/// The long-lived account token and the account it belongs to. `Debug` shows neither: the e-mail is personal
/// data (ADR-006 decision 10).
pub struct Account {
    pub email: String,
    pub token: Secret,
}

impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Account(<redacted>)")
    }
}

#[derive(Debug, Clone)]
pub struct ServiceToken {
    pub auth: Secret,
    pub expires: SystemTime,
}

/// Why Google refused, mapped to a fixed set so no `Error=` text is ever passed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    BadAuthentication,
    MissingDroidguard,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Google answered with `Error=`.
    Refused(Refusal),
    /// A required field is missing from Google's answer; holds the field name.
    Missing(&'static str),
    Http(HttpError),
    Store(keychain::Error),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(Refusal::BadAuthentication) => {
                f.write_str("Google refused the sign-in: bad authentication")
            }
            Self::Refused(Refusal::MissingDroidguard) => {
                f.write_str("Google refused the sign-in: it asked for a device integrity check")
            }
            Self::Refused(Refusal::Other) => f.write_str("Google refused the sign-in"),
            Self::Missing(field) => write!(f, "Google's sign-in answer has no {field}"),
            Self::Http(error) => write!(f, "could not reach Google: {error}"),
            Self::Store(error) => write!(f, "could not store the Google account: {error}"),
        }
    }
}

impl std::error::Error for AuthError {}

/// Talks to the auth endpoint under one [`Google`] base URL.
pub struct Client<'a> {
    http: &'a Http,
    url: String,
    allow_http: bool,
}

impl<'a> Client<'a> {
    pub fn new(http: &'a Http, google: &Google) -> Self {
        Self {
            http,
            url: format!("{}/auth", google.base),
            allow_http: google.allows_http(),
        }
    }

    /// R1: trades the `oauth_token` cookie from Google's sign-in page for the account token.
    pub fn exchange(&self, oauth_token: &Secret) -> Result<Account, AuthError> {
        let mut answer = self.call(
            oauth_token,
            Service::Ac2dm,
            &[("ACCESS_TOKEN", "1"), ("add_account", "1")],
        )?;
        Ok(Account {
            token: Secret::new(take(&mut answer, "Token")?),
            email: take(&mut answer, "Email")?,
        })
    }

    /// R2: a short-lived token for `service`, from the account token.
    pub fn service_token(
        &self,
        account: &Account,
        service: Service,
    ) -> Result<ServiceToken, AuthError> {
        self.service_token_at(account, service, SystemTime::now())
    }

    fn service_token_at(
        &self,
        account: &Account,
        service: Service,
        now: SystemTime,
    ) -> Result<ServiceToken, AuthError> {
        let extra = [("Email", account.email.as_str()), ("check_email", "1")];
        let mut answer = self.call(&account.token, service, &extra)?;
        let lifetime = answer
            .remove("Expires")
            .and_then(|seconds| seconds.parse().ok())
            .map_or(MAX_LIFETIME, Duration::from_secs)
            .min(MAX_LIFETIME);
        Ok(ServiceToken {
            auth: Secret::new(take(&mut answer, "Auth")?),
            expires: now + lifetime,
        })
    }

    /// Sends the fields R1 and R2 share, with `extra` after `Token` as upstream orders them, and returns the
    /// answer's fields. An `Error=` field is a refusal whatever the status; any other non-2xx is an HTTP error.
    fn call(
        &self,
        token: &Secret,
        service: Service,
        extra: &[(&str, &str)],
    ) -> Result<HashMap<String, String>, AuthError> {
        let (service, app) = service.names();
        let mut fields = vec![
            ("accountType", "HOSTED_OR_GOOGLE"),
            ("Token", token.expose()),
        ];
        fields.extend_from_slice(extra);
        fields.extend_from_slice(&[
            ("has_permission", "1"),
            ("service", service),
            ("source", "android"),
            ("app", app),
            ("device_country", "us"),
            ("lang", "en_US"),
            ("sdk_version", "36"),
            ("client_sig", CLIENT_SIG),
            ("system_partition", "1"),
            // Without it Google answers HTTP 400 `Error=MissingDroidguard`, upstream notes.
            ("droidguard_results", "null"),
        ]);
        let answer = self
            .http
            .post(&Post {
                url: &self.url,
                user_agent: USER_AGENT,
                headers: &[("app", app)],
                body: Body::Form(&fields),
                limit: ANSWER_LIMIT,
                allow_http: self.allow_http,
            })
            .map_err(AuthError::Http)?;
        let fields: HashMap<String, String> = String::from_utf8_lossy(&answer.body)
            .lines()
            .filter_map(|line| line.trim_end_matches('\r').split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        match fields.get("Error").map(String::as_str) {
            Some("BadAuthentication") => Err(AuthError::Refused(Refusal::BadAuthentication)),
            Some("MissingDroidguard") => Err(AuthError::Refused(Refusal::MissingDroidguard)),
            Some(_) => Err(AuthError::Refused(Refusal::Other)),
            None if answer.status >= 300 => Err(AuthError::Http(HttpError::Status(answer.status))),
            None => Ok(fields),
        }
    }
}

fn take(answer: &mut HashMap<String, String>, field: &'static str) -> Result<String, AuthError> {
    answer.remove(field).ok_or(AuthError::Missing(field))
}

/// Runs R1 and stores the account token. Returns the account's e-mail.
pub fn sign_in(
    client: &Client,
    store: &dyn TokenStore,
    oauth_token: &Secret,
) -> Result<String, AuthError> {
    let account = client.exchange(oauth_token)?;
    store
        .set(Key::AccountToken, &account.token)
        .map_err(AuthError::Store)?;
    Ok(account.email)
}

/// Service tokens for this process only, with their expiry; never stored (ADR-006 decision 10).
#[derive(Debug, Default)]
pub struct ServiceTokens {
    cache: Mutex<HashMap<Service, ServiceToken>>,
}

impl ServiceTokens {
    /// The cached token for `service` if it has not expired, else a new one from Google.
    pub fn get(
        &self,
        client: &Client,
        account: &Account,
        service: Service,
    ) -> Result<Secret, AuthError> {
        self.get_at(client, account, service, SystemTime::now())
    }

    fn get_at(
        &self,
        client: &Client,
        account: &Account,
        service: Service,
        now: SystemTime,
    ) -> Result<Secret, AuthError> {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(token) = cache.get(&service).filter(|token| now < token.expires) {
            return Ok(token.auth.clone());
        }
        let token = client.service_token_at(account, service, now)?;
        let auth = token.auth.clone();
        cache.insert(service, token);
        Ok(auth)
    }
}
