//! The one HTTP client bmac uses: blocking, rustls, with timeouts and a bmac user agent.
//!
//! [`HttpError`] carries no URL, header or body text in `Display` or `Debug`. Callers put tokens in URLs,
//! headers and bodies, and errors end up in logs and in the UI.

use std::fmt;
use std::io::{self, Read};
use std::time::Duration;

use ureq::Agent;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Applies to each read, so a large download that keeps moving is never cut off, but a stalled one is.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Total time for a small request read fully into memory.
const SMALL_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Debug builds only: [`Post::allow_http`] is honoured, for a mock server behind an endpoint override.
const ALLOW_HTTP: bool = cfg!(debug_assertions);

/// The `User-Agent` bmac sends, for example `bmac/0.1.0`.
pub fn user_agent() -> String {
    format!("bmac/{}", crate::app_version())
}

/// A shared HTTP agent. Cheap to clone; clones share connections.
#[derive(Clone)]
pub struct Http {
    agent: Agent,
    request_timeout: Duration,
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
        Self {
            agent,
            request_timeout: SMALL_REQUEST_TIMEOUT,
        }
    }

    #[cfg(all(test, debug_assertions))]
    fn with_request_timeout(request_timeout: Duration) -> Self {
        Self {
            request_timeout,
            ..Self::new()
        }
    }

    /// GETs `url` and returns the body. Any status other than 2xx is an error, and so is a body
    /// longer than `limit` bytes.
    pub fn get_bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, HttpError> {
        let mut response = self
            .agent
            .get(url)
            .config()
            .timeout_global(Some(self.request_timeout))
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

    /// Sends `post`. A 2xx or 4xx answer is returned with its body; a 3xx or 5xx is [`HttpError::Status`].
    pub fn post(&self, post: &Post) -> Result<Answer, HttpError> {
        let request = api_request(
            self.agent.post(post.url),
            self.request_timeout,
            post.user_agent,
            post.headers,
            post.allow_http,
        );
        let response = match &post.body {
            Body::Form(fields) => request
                .header("content-type", "application/x-www-form-urlencoded")
                .send(form(fields)),
            Body::Bytes(bytes) => request.send(*bytes),
        }
        .map_err(HttpError::from_ureq)?;
        answer(response, post.limit)
    }

    /// Sends `get` under the same rules as [`Http::post`].
    pub fn get(&self, get: &Get) -> Result<Answer, HttpError> {
        let request = api_request(
            self.agent.get(get.url),
            self.request_timeout,
            get.user_agent,
            get.headers,
            get.allow_http,
        );
        let response = request.call().map_err(HttpError::from_ureq)?;
        answer(response, get.limit)
    }
}

/// `request` under ADR-006 decision 6: no redirects, https only unless allowed, any status returned.
fn api_request<B>(
    request: ureq::RequestBuilder<B>,
    timeout: Duration,
    user_agent: &str,
    headers: &[(&str, &str)],
    allow_http: bool,
) -> ureq::RequestBuilder<B> {
    let mut request = request
        .config()
        .timeout_global(Some(timeout))
        .max_redirects(0)
        .https_only(!(ALLOW_HTTP && allow_http))
        .http_status_as_error(false)
        .build()
        .header("user-agent", user_agent);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request
}

/// A 2xx or 4xx answer with its body read up to `limit`; a 3xx or 5xx is [`HttpError::Status`].
fn answer(mut response: ureq::http::Response<ureq::Body>, limit: u64) -> Result<Answer, HttpError> {
    let status = response.status();
    if !(status.is_success() || status.is_client_error()) {
        return Err(HttpError::Status(status.as_u16()));
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(HttpError::from_ureq)?;
    Ok(Answer {
        status: status.as_u16(),
        body,
    })
}

fn form(fields: &[(&str, &str)]) -> String {
    fn encode(text: &str, out: &mut String) {
        for byte in text.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                out.push(char::from(byte));
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    let mut out = String::new();
    for (index, (name, value)) in fields.iter().enumerate() {
        if index > 0 {
            out.push('&');
        }
        encode(name, &mut out);
        out.push('=');
        encode(value, &mut out);
    }
    out
}

/// A POST to a Google API (ADR-006 decision 6): no redirects, https only, and a 4xx answer comes back with its
/// body because the auth endpoint explains a refusal there.
pub struct Post<'a> {
    pub url: &'a str,
    pub user_agent: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub body: Body<'a>,
    /// Longest body read, for 2xx and 4xx answers alike.
    pub limit: u64,
    /// Debug builds only: allow a plain http URL.
    pub allow_http: bool,
}

/// A GET to a Google API, under the rules of [`Post`].
pub struct Get<'a> {
    pub url: &'a str,
    pub user_agent: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    /// Longest body read, for 2xx and 4xx answers alike.
    pub limit: u64,
    /// Debug builds only: allow a plain http URL.
    pub allow_http: bool,
}

pub enum Body<'a> {
    /// Sent as `application/x-www-form-urlencoded`, each byte other than `A-Za-z0-9-._~` percent-encoded as
    /// upstream's libcurl does.
    Form(&'a [(&'a str, &'a str)]),
    /// Sent as given, for example gzip-compressed protobuf; the caller names its `content-type` and
    /// `content-encoding` in [`Post::headers`].
    Bytes(&'a [u8]),
}

/// A 2xx or 4xx answer. `Debug` shows the status and body length only: the body can hold tokens.
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Answer({}, {} bytes)", self.status, self.body.len())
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
    /// The URL is not https and plain http is not allowed.
    NotHttps,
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
            ureq::Error::RequireHttpsOnly(_) => Self::NotHttps,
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
            Self::NotHttps => f.write_str("the request URL is not https"),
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

    fn post_to<'a>(url: &'a str, body: Body<'a>) -> Post<'a> {
        Post {
            url,
            user_agent: "test-agent/1.0",
            headers: &[("app", "com.example.app")],
            body,
            limit: 64,
            allow_http: true,
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn post_sends_encoded_form_with_its_user_agent_and_headers() {
        let mut server = mockito::Server::new();
        let mock = server
            .mock("POST", "/auth")
            .match_header("user-agent", "test-agent/1.0")
            .match_header("app", "com.example.app")
            .match_header("content-type", "application/x-www-form-urlencoded")
            .match_body("a=1&Token=x%20y%2Fz%2B%3D%26~._-")
            .with_body("ok")
            .create();
        let url = format!("{}/auth", server.url());
        let answer = Http::new()
            .post(&post_to(
                &url,
                Body::Form(&[("a", "1"), ("Token", "x y/z+=&~._-")]),
            ))
            .unwrap();
        assert_eq!((answer.status, answer.body.as_slice()), (200, &b"ok"[..]));
        mock.assert();
    }

    #[cfg(debug_assertions)]
    #[test]
    fn post_sends_bytes_as_given() {
        let mut server = mockito::Server::new();
        let mock = server
            .mock("POST", "/checkin")
            .match_header("content-encoding", "gzip")
            .match_body(vec![0x1f, 0x8b, 0])
            .create();
        let url = format!("{}/checkin", server.url());
        let mut post = post_to(&url, Body::Bytes(&[0x1f, 0x8b, 0]));
        post.headers = &[("content-encoding", "gzip")];
        assert_eq!(Http::new().post(&post).unwrap().status, 200);
        mock.assert();
    }

    #[cfg(debug_assertions)]
    #[test]
    fn post_returns_a_4xx_body_and_hides_it_from_debug() {
        let mut server = mockito::Server::new();
        server
            .mock("POST", "/auth")
            .with_status(403)
            .with_body(format!("Error={SECRET}"))
            .create();
        let url = format!("{}/auth", server.url());
        let answer = Http::new().post(&post_to(&url, Body::Form(&[]))).unwrap();
        assert_eq!(answer.status, 403);
        assert_eq!(answer.body, format!("Error={SECRET}").into_bytes());
        assert_eq!(format!("{answer:?}"), "Answer(403, 24 bytes)");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn post_neither_follows_a_redirect_nor_reports_5xx_bodies() {
        let mut server = mockito::Server::new();
        let target = server.mock("POST", "/elsewhere").expect(0).create();
        server
            .mock("POST", "/moved")
            .match_query(mockito::Matcher::Any)
            .with_status(302)
            .with_header("location", "/elsewhere")
            .create();
        server
            .mock("POST", "/broken")
            .match_query(mockito::Matcher::Any)
            .with_status(500)
            .with_body(SECRET)
            .create();
        for (path, code) in [("/moved", 302), ("/broken", 500)] {
            let url = format!("{}{path}?token={SECRET}", server.url());
            let error = Http::new()
                .post(&post_to(&url, Body::Form(&[])))
                .unwrap_err();
            assert_eq!(error, HttpError::Status(code));
            assert_no_leak(&error, &server.url());
        }
        target.assert();
    }

    #[cfg(debug_assertions)]
    #[test]
    fn post_body_over_limit_is_an_error() {
        let mut server = mockito::Server::new();
        server
            .mock("POST", "/auth")
            .with_status(400)
            .with_body("x".repeat(65))
            .create();
        let url = format!("{}/auth", server.url());
        let error = Http::new()
            .post(&post_to(&url, Body::Form(&[])))
            .unwrap_err();
        assert_eq!(error, HttpError::TooLarge);
    }

    fn get_from(url: &str) -> Get<'_> {
        Get {
            url,
            user_agent: "test-agent/1.0",
            headers: &[("x-test", "1")],
            limit: 64,
            allow_http: true,
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn get_sends_its_user_agent_and_headers_and_returns_a_4xx_body_unredirected() {
        let mut server = mockito::Server::new();
        let target = server.mock("GET", "/elsewhere").expect(0).create();
        server
            .mock("GET", "/toc")
            .match_header("user-agent", "test-agent/1.0")
            .match_header("x-test", "1")
            .with_status(403)
            .with_body("refused")
            .create();
        server
            .mock("GET", "/moved")
            .with_status(302)
            .with_header("location", "/elsewhere")
            .create();
        let url = format!("{}/toc", server.url());
        let answer = Http::new().get(&get_from(&url)).unwrap();
        assert_eq!(
            (answer.status, answer.body.as_slice()),
            (403, &b"refused"[..])
        );
        let moved = format!("{}/moved", server.url());
        assert_eq!(
            Http::new().get(&get_from(&moved)).unwrap_err(),
            HttpError::Status(302)
        );
        target.assert();
    }

    #[cfg(debug_assertions)]
    #[test]
    fn get_body_over_limit_is_an_error() {
        let mut server = mockito::Server::new();
        server
            .mock("GET", "/toc")
            .with_body("x".repeat(65))
            .create();
        let url = format!("{}/toc", server.url());
        assert_eq!(
            Http::new().get(&get_from(&url)).unwrap_err(),
            HttpError::TooLarge
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_request_with_no_answer_times_out_without_url() {
        // The listener's backlog takes the connection, so the request is sent and nothing ever answers it.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let url = format!("{base}/toc?token={SECRET}");
        let http = Http::with_request_timeout(Duration::from_millis(300));
        let started = std::time::Instant::now();
        let error = http.get(&get_from(&url)).unwrap_err();
        // Well under READ_TIMEOUT, so only the request timeout can have ended the call.
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(error, HttpError::Timeout);
        assert_no_leak(&error, &base);
        drop(listener);
    }

    #[test]
    fn get_refuses_plain_http_unless_allowed() {
        let mut server = mockito::Server::new();
        let mock = server.mock("GET", "/toc").expect(0).create();
        let url = format!("{}/toc?token={SECRET}", server.url());
        let mut get = get_from(&url);
        get.allow_http = false;
        let error = Http::new().get(&get).unwrap_err();
        assert_eq!(error, HttpError::NotHttps);
        assert_no_leak(&error, &server.url());
        mock.assert();
    }

    #[test]
    fn plain_http_is_allowed_exactly_in_debug_builds() {
        assert_eq!(ALLOW_HTTP, cfg!(debug_assertions));
    }

    // The gate runs debug tests only; `cargo test --release` checks the release wiring itself.
    #[cfg(not(debug_assertions))]
    #[test]
    fn release_build_refuses_plain_http_even_when_allowed() {
        let mut server = mockito::Server::new();
        let mock = server.mock("POST", "/auth").expect(0).create();
        let url = format!("{}/auth", server.url());
        let error = Http::new()
            .post(&post_to(&url, Body::Form(&[])))
            .unwrap_err();
        assert_eq!(error, HttpError::NotHttps);
        mock.assert();
    }

    #[test]
    fn post_refuses_plain_http_unless_allowed() {
        let mut server = mockito::Server::new();
        let mock = server.mock("POST", "/auth").expect(0).create();
        let url = format!("{}/auth?token={SECRET}", server.url());
        let mut post = post_to(&url, Body::Form(&[]));
        post.allow_http = false;
        let error = Http::new().post(&post).unwrap_err();
        assert_eq!(error, HttpError::NotHttps);
        assert_no_leak(&error, &server.url());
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
