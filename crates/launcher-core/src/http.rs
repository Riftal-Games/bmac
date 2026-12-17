//! The one HTTP client bmac uses: blocking, rustls, with timeouts and a bmac user agent.
//!
//! [`HttpError`] carries no URL, header or body text in `Display` or `Debug`. Later callers put tokens in
//! URLs and headers, and errors end up in logs and in the UI.

use std::fmt;
use std::io::{self, Read};
use std::time::Duration;

use ureq::Agent;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Applies to each read, so a large download that keeps moving is never cut off, but a stalled one is.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Total time for a small request read fully into memory.
const SMALL_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// The `User-Agent` bmac sends, for example `bmac/0.1.0`.
pub fn user_agent() -> String {
    format!("bmac/{}", crate::app_version())
}

/// A shared HTTP agent. Cheap to clone; clones share connections.
#[derive(Clone)]
pub struct Http {
    agent: Agent,
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

impl Http {
    pub fn new() -> Self {
        // ureq's `trace` log prints full URLs, which carry tokens, so a logger added later must cap `ureq` at
        // `debug`.
        let agent = Agent::config_builder()
            .user_agent(user_agent())
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .build()
            .new_agent();
        Self { agent }
    }

    /// GETs `url` and returns the body. Any status other than 2xx is an error, and so is a body
    /// longer than `limit` bytes.
    pub fn get_bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, HttpError> {
        let mut response = self
            .agent
            .get(url)
            .config()
            .timeout_global(Some(SMALL_REQUEST_TIMEOUT))
            .build()
            .call()
            .map_err(HttpError::from_ureq)?;
        response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(HttpError::from_ureq)
    }

    /// GETs `url` with `headers` added and returns the response with its body unread. Follows no redirect: a
    /// 3xx comes back like a 2xx, for the caller to follow. A 4xx or 5xx is an error.
    pub fn get_stream(&self, url: &str, headers: &[(&str, &str)]) -> Result<Stream, HttpError> {
        let mut request = self.agent.get(url).config().max_redirects(0).build();
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request.call().map_err(HttpError::from_ureq)?;
        Ok(Stream { response })
    }
}

/// A response whose body has not been read yet.
pub struct Stream {
    response: ureq::http::Response<ureq::Body>,
}

impl Stream {
    pub fn status(&self) -> u16 {
        self.response.status().as_u16()
    }

    /// The header's value, if present and valid text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.response.headers().get(name)?.to_str().ok()
    }

    /// The body, with no length limit. Turn a read error into an [`HttpError`] with [`HttpError::from_io`]
    /// rather than showing it.
    pub fn body(&mut self) -> impl Read + '_ {
        self.response.body_mut().as_reader()
    }
}

/// Why a request failed. Holds no URL, header or body text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HttpError {
    /// The server answered with this non-2xx status.
    Status(u16),
    Timeout,
    /// Name lookup or the TCP connection failed.
    Connect,
    Tls,
    /// The body was longer than the caller's limit.
    TooLarge,
    InvalidUrl,
    Io(io::ErrorKind),
    Other,
}

impl HttpError {
    fn from_ureq(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(code) => Self::Status(code),
            ureq::Error::Timeout(_) => Self::Timeout,
            ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => Self::Connect,
            ureq::Error::Tls(_) | ureq::Error::Pem(_) | ureq::Error::Rustls(_) => Self::Tls,
            ureq::Error::BodyExceedsLimit(_) => Self::TooLarge,
            ureq::Error::BadUri(_) => Self::InvalidUrl,
            ureq::Error::Io(io) => Self::from_io(io),
            _ => Self::Other,
        }
    }

    /// Classifies an error from reading a [`Stream`] body, dropping its text.
    pub fn from_io(error: io::Error) -> Self {
        match error.downcast::<ureq::Error>() {
            Ok(inner) => Self::from_ureq(inner),
            Err(error) => match error.kind() {
                io::ErrorKind::TimedOut => Self::Timeout,
                io::ErrorKind::ConnectionRefused => Self::Connect,
                kind => Self::Io(kind),
            },
        }
    }
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(code) => write!(f, "the server answered HTTP {code}"),
            Self::Timeout => f.write_str("the request timed out"),
            Self::Connect => f.write_str("could not connect to the server"),
            Self::Tls => f.write_str("the secure connection failed"),
            Self::TooLarge => f.write_str("the response was larger than expected"),
            Self::InvalidUrl => f.write_str("the request URL is invalid"),
            Self::Io(kind) => write!(f, "network error: {kind}"),
            Self::Other => f.write_str("the HTTP request failed"),
        }
    }
}

impl std::error::Error for HttpError {}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "s3cr3t-token-value";

    fn assert_no_leak(error: &HttpError, server_url: &str) {
        for text in [error.to_string(), format!("{error:?}")] {
            assert!(!text.contains(SECRET), "secret leaked: {text}");
            assert!(!text.contains(server_url), "URL leaked: {text}");
            assert!(!text.contains("127.0.0.1"), "host leaked: {text}");
        }
    }

    #[test]
    fn sends_bmac_user_agent_and_returns_body() {
        let mut server = mockito::Server::new();
        let mock = server
            .mock("GET", "/file")
            .match_header("user-agent", user_agent().as_str())
            .with_body("hello")
            .create();
        let body = Http::new()
            .get_bytes(&format!("{}/file", server.url()), 1024)
            .unwrap();
        assert_eq!(body, b"hello");
        mock.assert();
    }

    #[test]
    fn user_agent_names_bmac_and_version() {
        assert_eq!(user_agent(), format!("bmac/{}", crate::app_version()));
    }

    #[test]
    fn non_2xx_is_a_status_error_without_url() {
        let mut server = mockito::Server::new();
        server
            .mock("GET", "/file")
            .match_query(mockito::Matcher::Any)
            .with_status(503)
            .with_body(SECRET)
            .create();
        let url = format!("{}/file?token={SECRET}", server.url());
        let error = Http::new().get_bytes(&url, 1024).unwrap_err();
        assert_eq!(error, HttpError::Status(503));
        assert_no_leak(&error, &server.url());
    }

    #[test]
    fn body_over_limit_is_an_error() {
        let mut server = mockito::Server::new();
        server.mock("GET", "/file").with_body("0123456789").create();
        let error = Http::new()
            .get_bytes(&format!("{}/file", server.url()), 4)
            .unwrap_err();
        assert_eq!(error, HttpError::TooLarge);
    }

    #[test]
    fn get_stream_sends_headers_and_returns_a_redirect_unfollowed() {
        let mut server = mockito::Server::new();
        let mock = server
            .mock("GET", "/file")
            .match_header("cookie", "a=b")
            .with_status(302)
            .with_header("location", "/elsewhere")
            .create();
        let stream = Http::new()
            .get_stream(&format!("{}/file", server.url()), &[("cookie", "a=b")])
            .unwrap();
        assert_eq!(stream.status(), 302);
        assert_eq!(stream.header("location"), Some("/elsewhere"));
        mock.assert();
    }

    #[test]
    fn refused_connection_is_an_error_without_url() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let base = format!("http://{addr}");
        let error = Http::new()
            .get_bytes(&format!("{base}/file?token={SECRET}"), 1024)
            .unwrap_err();
        assert_eq!(error, HttpError::Connect);
        assert_no_leak(&error, &base);
    }
}
