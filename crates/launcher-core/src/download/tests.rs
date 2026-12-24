// The items marked `cfg(debug_assertions)` serve downloads from a plain-http mock server, which only the
// debug-only http override allows. Release test builds leave them out and run the rest.

use std::fs;
#[cfg(debug_assertions)]
use std::io::{Read, Write};
#[cfg(debug_assertions)]
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use mockito::{Matcher, Server};
#[cfg(debug_assertions)]
use sha2::Digest as _;

use super::*;

const COOKIE: &str = "DownloadAuth=s3cr3t-cookie";
const TOKEN: &str = "t0ken-in-query";
const UA: &str = "AndroidDownloadManager/test";
const FREE: &dyn Fn(&Path) -> io::Result<u64> = &|_| Ok(u64::MAX);

/// Larger than one read buffer, so a download takes several reads.
#[cfg(debug_assertions)]
fn body() -> Vec<u8> {
    (0..300_000u32).map(|i| (i % 251) as u8).collect()
}

#[cfg(debug_assertions)]
fn len(bytes: &[u8]) -> u64 {
    bytes.len() as u64
}

#[cfg(debug_assertions)]
fn sha256(bytes: &[u8]) -> Digest {
    Digest::Sha256(sha2::Sha256::digest(bytes).as_slice().try_into().unwrap())
}

/// A folder of its own under the system temp folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("bmac-download-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn target(&self) -> PathBuf {
        self.0.join("base.apk")
    }

    fn part(&self) -> PathBuf {
        self.0.join("base.apk.part")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One download as a test sets it up. Plain http is allowed to the first URL's origin unless a test says otherwise.
struct Get<'a> {
    url: &'a str,
    size: u64,
    digest: Option<Digest>,
    http_origins: Vec<&'a str>,
    allowed_hosts: Option<Vec<&'a str>>,
    free_space: &'a dyn Fn(&Path) -> io::Result<u64>,
    /// Sets the cancel flag once progress reaches this; 0 sets it before the download starts.
    cancel_at: u64,
}

fn get(url: &str, size: u64) -> Get<'_> {
    Get {
        url,
        size,
        digest: None,
        http_origins: vec![url],
        allowed_hosts: None,
        free_space: FREE,
        cancel_at: u64::MAX,
    }
}

struct Outcome {
    result: Result<(), DownloadError>,
    /// Only the plain-http tests read it, and release builds leave those out.
    #[cfg_attr(not(debug_assertions), expect(dead_code))]
    progress: Vec<u64>,
}

impl Get<'_> {
    fn run(&self, target: &Path) -> Outcome {
        let cancel = AtomicBool::new(self.cancel_at == 0);
        let mut progress = Vec::new();
        let download = Download {
            url: self.url,
            user_agent: UA,
            headers: &[("cookie", COOKIE)],
            size: self.size,
            digest: self.digest,
            http_origins: &self.http_origins,
            allowed_hosts: self.allowed_hosts.as_deref(),
        };
        let checks = Checks {
            free_space: self.free_space,
        };
        let mut on_progress = |done| {
            progress.push(done);
            if done >= self.cancel_at {
                cancel.store(true, Ordering::Relaxed);
            }
        };
        let result = run(
            &Http::new(),
            &download,
            target,
            &mut on_progress,
            &cancel,
            &checks,
        );
        Outcome { result, progress }
    }
}

fn url(server: &Server, path: &str) -> String {
    format!("{}{path}?token={TOKEN}", server.url())
}

/// The first request's mock: answers whatever query the URL carries.
#[cfg(debug_assertions)]
fn mock(server: &mut Server, path: &str) -> mockito::Mock {
    server.mock("GET", path).match_query(Matcher::Any)
}

fn assert_no_leak(error: &DownloadError) {
    for text in [error.to_string(), format!("{error:?}")] {
        for secret in [TOKEN, COOKIE, "s3cr3t", "127.0.0.1", "token="] {
            assert!(!text.contains(secret), "{secret:?} leaked: {text}");
        }
    }
}

/// Answers one request with `response` as written, then closes the connection.
#[cfg(debug_assertions)]
fn raw_server(response: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while !request.ends_with(b"\r\n\r\n") && socket.read(&mut byte).unwrap() == 1 {
            request.push(byte[0]);
        }
        socket.write_all(&response).unwrap();
    });
    format!("http://{address}/file?token={TOKEN}")
}

#[cfg(debug_assertions)]
#[test]
fn full_download_sends_headers_and_reports_monotonic_progress() {
    let scratch = Scratch::new("full");
    let body = body();
    let mut server = Server::new();
    let file = mock(&mut server, "/file")
        .match_header("user-agent", UA)
        .match_header("cookie", COOKIE)
        .match_header("accept-encoding", "identity")
        .match_header("range", Matcher::Missing)
        .with_body(&body)
        .create();
    let url = url(&server, "/file");
    let outcome = Get {
        digest: Some(sha256(&body)),
        ..get(&url, len(&body))
    }
    .run(&scratch.target());
    outcome.result.unwrap();
    file.assert();
    assert_eq!(fs::read(scratch.target()).unwrap(), body);
    assert!(!scratch.part().exists());
    assert!(outcome.progress.len() > 1, "{:?}", outcome.progress);
    assert!(outcome.progress.is_sorted(), "{:?}", outcome.progress);
    assert_eq!(outcome.progress.last(), Some(&len(&body)));
}

#[cfg(debug_assertions)]
#[test]
fn resumes_from_part_when_server_answers_206() {
    let scratch = Scratch::new("resume");
    let body = body();
    fs::write(scratch.part(), &body[..1000]).unwrap();
    let mut server = Server::new();
    let file = mock(&mut server, "/file")
        .match_header("range", "bytes=1000-")
        .with_status(206)
        .with_header(
            "content-range",
            &format!("bytes 1000-{}/{}", body.len() - 1, body.len()),
        )
        .with_body(&body[1000..])
        .create();
    let url = url(&server, "/file");
    let outcome = Get {
        digest: Some(sha256(&body)),
        ..get(&url, len(&body))
    }
    .run(&scratch.target());
    outcome.result.unwrap();
    file.assert();
    assert_eq!(fs::read(scratch.target()).unwrap(), body);
    assert_eq!(outcome.progress.first(), Some(&1000));
    assert!(outcome.progress.is_sorted(), "{:?}", outcome.progress);
    assert_eq!(outcome.progress.last(), Some(&len(&body)));
}

#[cfg(debug_assertions)]
#[test]
fn a_part_another_download_writes_to_is_refused_and_left_alone() {
    let scratch = Scratch::new("in-use");
    let body = body();
    let mut server = Server::new();
    let file = mock(&mut server, "/file")
        .with_body(&body)
        .expect(1)
        .create();
    let url = url(&server, "/file");
    let second = Get {
        digest: Some(sha256(&body)),
        ..get(&url, len(&body))
    };
    let download = Download {
        url: &url,
        user_agent: UA,
        headers: &[],
        size: len(&body),
        digest: Some(sha256(&body)),
        http_origins: &[&url],
        allowed_hosts: None,
    };
    let mut refused = Vec::new();

    let first = super::download(
        &Http::new(),
        &download,
        &scratch.target(),
        &mut |done| {
            refused.push(second.run(&scratch.target()).result);
            assert_eq!(fs::metadata(scratch.part()).unwrap().len(), done);
        },
        &AtomicBool::new(false),
    );

    first.unwrap();
    assert!(refused.len() > 1);
    assert!(
        refused
            .iter()
            .all(|result| *result == Err(DownloadError::InUse)),
        "{refused:?}"
    );
    file.assert();
    assert_eq!(fs::read(scratch.target()).unwrap(), body);
}

#[cfg(debug_assertions)]
#[test]
fn restarts_from_zero_when_server_ignores_range() {
    let scratch = Scratch::new("ignored-range");
    let body = body();
    fs::write(scratch.part(), vec![0xEE; 1000]).unwrap();
    let mut server = Server::new();
    mock(&mut server, "/file")
        .match_header("range", "bytes=1000-")
        .with_body(&body)
        .create();
    let url = url(&server, "/file");
    let outcome = Get {
        digest: Some(sha256(&body)),
        ..get(&url, len(&body))
    }
    .run(&scratch.target());
    outcome.result.unwrap();
    assert_eq!(fs::read(scratch.target()).unwrap(), body);
    assert!(outcome.progress.is_sorted(), "{:?}", outcome.progress);
}

#[cfg(debug_assertions)]
#[test]
fn part_larger_than_the_size_restarts_without_range() {
    let scratch = Scratch::new("part-too-large");
    fs::write(scratch.part(), [0xEE; 10]).unwrap();
    let mut server = Server::new();
    let file = mock(&mut server, "/file")
        .match_header("range", Matcher::Missing)
        .with_body("abc")
        .create();
    let url = url(&server, "/file");
    get(&url, 3).run(&scratch.target()).result.unwrap();
    file.assert();
    assert_eq!(fs::read(scratch.target()).unwrap(), b"abc");
}

/// A 206 at the wrong offset or a 416 would fail the same way on every later try, so the `.part` goes and the
/// download starts again from zero.
#[cfg(debug_assertions)]
#[test]
fn refused_or_misplaced_range_restarts_from_zero() {
    let body = body();
    let wrong_start = format!("bytes 999-{}/{}", body.len() - 1, body.len());
    for (test, status, content_range) in [
        ("misplaced", 206, Some(wrong_start)),
        ("refused", 416, None),
    ] {
        let scratch = Scratch::new(test);
        fs::write(scratch.part(), &body[..1000]).unwrap();
        let mut server = Server::new();
        let mut ranged = mock(&mut server, "/file")
            .match_header("range", "bytes=1000-")
            .with_status(status);
        if let Some(content_range) = &content_range {
            ranged = ranged
                .with_header("content-range", content_range)
                .with_body(&body[999..]);
        }
        ranged.create();
        let whole = mock(&mut server, "/file")
            .match_header("range", Matcher::Missing)
            .with_body(&body)
            .create();
        let url = url(&server, "/file");
        let outcome = Get {
            digest: Some(sha256(&body)),
            ..get(&url, len(&body))
        }
        .run(&scratch.target());
        outcome.result.unwrap();
        whole.assert();
        assert_eq!(fs::read(scratch.target()).unwrap(), body, "{test}");
        assert!(
            outcome.progress.is_sorted(),
            "{test}: {:?}",
            outcome.progress
        );
    }
}

#[test]
fn content_range_must_be_exactly_the_one_asked_for() {
    assert_eq!(
        check_content_range(Some("bytes 1000-4999/5000"), 1000, 5000),
        Ok(())
    );
    assert_eq!(
        check_content_range(Some("bytes 1000-4999/6000"), 1000, 5000),
        Err(size_mismatch(5000, 6000))
    );
    for bad in [
        None,
        Some("bytes 999-4999/5000"),
        Some("bytes 1001-4999/5000"),
        Some("bytes 1000-4998/5000"),
        Some("bytes 1000-10/5000"),
        Some("bytes */5000"),
        Some("bytes 1000-4999"),
        Some("bytes 1000-4999/*"),
        Some("items 1000-4999/5000"),
        Some("bytes +1000-4999/5000"),
        Some("bytes 1000-+4999/5000"),
        Some("bytes 1000 -4999/5000"),
        Some("bytes 1000-4999/5000 "),
        Some(""),
    ] {
        assert_eq!(
            check_content_range(bad, 1000, 5000),
            Err(DownloadError::BadRange),
            "{bad:?}"
        );
    }
}

#[cfg(debug_assertions)]
#[test]
fn size_mismatch_deletes_part_and_names_the_check() {
    let scratch = Scratch::new("size");
    let body = body();
    let mut server = Server::new();
    let sent = body.clone();
    // Chunked, so no Content-Length warns early: bytes reach the `.part` before the size check fails.
    mock(&mut server, "/file")
        .with_chunked_body(move |out| out.write_all(&sent))
        .create();
    let url = url(&server, "/file");
    let error = get(&url, len(&body) - 1)
        .run(&scratch.target())
        .result
        .unwrap_err();
    assert!(
        matches!(error, DownloadError::SizeMismatch { .. }),
        "{error:?}"
    );
    assert!(error.to_string().contains("size"), "{error}");
    assert_no_leak(&error);
    assert!(!scratch.part().exists());
    assert!(!scratch.target().exists());
}

#[cfg(debug_assertions)]
#[test]
fn wrong_total_in_content_range_deletes_part() {
    let scratch = Scratch::new("wrong-total");
    fs::write(scratch.part(), [1; 1000]).unwrap();
    let mut server = Server::new();
    mock(&mut server, "/file")
        .with_status(206)
        .with_header("content-range", "bytes 1000-5999/6000")
        .with_body([2; 5000])
        .create();
    let url = url(&server, "/file");
    let error = get(&url, 5000).run(&scratch.target()).result.unwrap_err();
    assert_eq!(error, size_mismatch(5000, 6000));
    assert!(!scratch.part().exists());
}

#[cfg(debug_assertions)]
#[test]
fn hash_mismatch_deletes_part_and_names_the_check() {
    let scratch = Scratch::new("hash");
    let body = body();
    let mut server = Server::new();
    mock(&mut server, "/file").with_body(&body).create();
    let url = url(&server, "/file");
    for digest in [sha256(b"other"), Digest::Sha1([0; 20])] {
        let error = Get {
            digest: Some(digest),
            ..get(&url, len(&body))
        }
        .run(&scratch.target())
        .result
        .unwrap_err();
        assert_eq!(error, DownloadError::HashMismatch);
        assert!(error.to_string().contains("hash"), "{error}");
        assert_no_leak(&error);
        assert!(!scratch.part().exists());
        assert!(!scratch.target().exists());
    }
}

#[cfg(debug_assertions)]
#[test]
fn sha1_digest_is_checked() {
    let scratch = Scratch::new("sha1");
    let body = body();
    let mut server = Server::new();
    mock(&mut server, "/file").with_body(&body).create();
    let url = url(&server, "/file");
    let digest = Digest::Sha1(sha1::Sha1::digest(&body).as_slice().try_into().unwrap());
    Get {
        digest: Some(digest),
        ..get(&url, len(&body))
    }
    .run(&scratch.target())
    .result
    .unwrap();
    assert_eq!(fs::read(scratch.target()).unwrap(), body);
}

#[cfg(debug_assertions)]
#[test]
fn truncated_body_keeps_part_for_resume() {
    let scratch = Scratch::new("truncated");
    let mut response =
        b"HTTP/1.1 200 OK\r\nContent-Length: 5000\r\nConnection: close\r\n\r\n".to_vec();
    response.extend_from_slice(&[7; 2000]);
    let url = raw_server(response);
    let error = get(&url, 5000).run(&scratch.target()).result.unwrap_err();
    assert!(matches!(error, DownloadError::Http(_)), "{error:?}");
    assert_no_leak(&error);
    assert_eq!(fs::read(scratch.part()).unwrap(), vec![7; 2000]);
    assert!(!scratch.target().exists());
}

#[cfg(debug_assertions)]
#[test]
fn cancel_stops_and_keeps_part() {
    let scratch = Scratch::new("cancel");
    let body = body();
    let mut server = Server::new();
    mock(&mut server, "/file").with_body(&body).create();
    let url = url(&server, "/file");
    let outcome = Get {
        cancel_at: 1,
        ..get(&url, len(&body))
    }
    .run(&scratch.target());
    assert_eq!(outcome.result, Err(DownloadError::Cancelled));
    let kept = fs::metadata(scratch.part()).unwrap().len();
    assert!(kept > 0 && kept < len(&body), "{kept}");
    assert!(!scratch.target().exists());
}

#[test]
fn cancel_before_a_request_sends_none() {
    let scratch = Scratch::new("cancel-first");
    let mut server = Server::new();
    let any = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let outcome = Get {
        cancel_at: 0,
        ..get(&url, 3)
    }
    .run(&scratch.target());
    assert_eq!(outcome.result, Err(DownloadError::Cancelled));
    any.assert();
}

#[cfg(debug_assertions)]
#[test]
fn redirect_to_same_host_keeps_cookie() {
    let scratch = Scratch::new("redirect-same");
    let mut server = Server::new();
    mock(&mut server, "/start")
        .with_status(302)
        .with_header("location", "/file")
        .create();
    let file = server
        .mock("GET", "/file")
        .match_header("cookie", COOKIE)
        .with_body("abc")
        .create();
    let url = url(&server, "/start");
    get(&url, 3).run(&scratch.target()).result.unwrap();
    file.assert();
}

#[cfg(debug_assertions)]
#[test]
fn redirect_to_other_host_drops_cookie() {
    let mut other = Server::new();
    let other_host = other.host_with_port();
    let file = other
        .mock("GET", "/file")
        .match_header("cookie", Matcher::Missing)
        .match_header("user-agent", UA)
        .with_body("abc")
        .expect(2)
        .create();
    for location in [
        format!("http://{other_host}/file"),
        format!("//{other_host}/file"),
    ] {
        let scratch = Scratch::new("redirect-other");
        let mut server = Server::new();
        mock(&mut server, "/start")
            .with_status(302)
            .with_header("location", &location)
            .create();
        let url = url(&server, "/start");
        let other_url = other.url();
        Get {
            http_origins: vec![&url, &other_url],
            ..get(&url, 3)
        }
        .run(&scratch.target())
        .result
        .unwrap();
    }
    file.assert();
}

#[cfg(debug_assertions)]
#[test]
fn redirect_with_userinfo_is_refused() {
    let scratch = Scratch::new("redirect-userinfo");
    let mut other = Server::new();
    let none = other.mock("GET", Matcher::Any).expect(0).create();
    let mut server = Server::new();
    let location = format!(
        "http://{}@{}/file",
        server.host_with_port(),
        other.host_with_port()
    );
    mock(&mut server, "/start")
        .with_status(302)
        .with_header("location", &location)
        .create();
    let url = url(&server, "/start");
    let other_url = other.url();
    let error = Get {
        http_origins: vec![&url, &other_url],
        ..get(&url, 3)
    }
    .run(&scratch.target())
    .result
    .unwrap_err();
    assert_eq!(error, DownloadError::BadResponse);
    none.assert();
}

#[cfg(debug_assertions)]
#[test]
fn redirect_to_plain_http_elsewhere_is_refused() {
    let scratch = Scratch::new("redirect-http");
    let mut other = Server::new();
    let none = other.mock("GET", Matcher::Any).expect(0).create();
    let mut server = Server::new();
    mock(&mut server, "/start")
        .with_status(302)
        .with_header("location", &format!("{}/file", other.url()))
        .create();
    let url = url(&server, "/start");
    let error = get(&url, 3).run(&scratch.target()).result.unwrap_err();
    assert_eq!(error, DownloadError::NotHttps);
    assert_no_leak(&error);
    none.assert();
}

#[cfg(debug_assertions)]
#[test]
fn redirects_stop_after_five() {
    let scratch = Scratch::new("redirect-loop");
    let mut server = Server::new();
    // The first request, then the five redirects ADR-006 allows.
    let looped = mock(&mut server, "/loop")
        .with_status(302)
        .with_header("location", "/loop")
        .expect(6)
        .create();
    let url = url(&server, "/loop");
    let error = get(&url, 3).run(&scratch.target()).result.unwrap_err();
    assert_eq!(error, DownloadError::TooManyRedirects);
    looped.assert();
}

#[test]
fn plain_http_is_refused_without_an_override() {
    let scratch = Scratch::new("https");
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let error = Get {
        http_origins: vec![],
        ..get(&url, 3)
    }
    .run(&scratch.target())
    .result
    .unwrap_err();
    assert_eq!(error, DownloadError::NotHttps);
    assert_no_leak(&error);
    none.assert();
}

#[test]
fn first_url_outside_the_allowed_hosts_sends_no_request() {
    let scratch = Scratch::new("host-first");
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let error = Get {
        allowed_hosts: Some(vec!["github.com"]),
        ..get(&url, 3)
    }
    .run(&scratch.target())
    .result
    .unwrap_err();
    assert_eq!(error, DownloadError::HostNotAllowed);
    assert_no_leak(&error);
    none.assert();
    assert!(!scratch.part().exists());
}

/// The target is the other server under the name `localhost`, a host outside the list, with plain http allowed to
/// it so that only the host check can refuse it.
#[cfg(debug_assertions)]
#[test]
fn redirect_outside_the_allowed_hosts_sends_no_request_there() {
    let scratch = Scratch::new("host-redirect-out");
    let mut other = Server::new();
    let none = other.mock("GET", Matcher::Any).expect(0).create();
    let other_url = format!("http://localhost:{}", other.socket_address().port());
    let mut server = Server::new();
    let start = mock(&mut server, "/start")
        .with_status(302)
        .with_header("location", &format!("{other_url}/file?token={TOKEN}"))
        .create();
    let url = url(&server, "/start");
    let error = Get {
        http_origins: vec![&url, &other_url],
        allowed_hosts: Some(vec!["127.0.0.1"]),
        ..get(&url, 3)
    }
    .run(&scratch.target())
    .result
    .unwrap_err();
    assert_eq!(error, DownloadError::HostNotAllowed);
    assert_no_leak(&error);
    for text in [error.to_string(), format!("{error:?}")] {
        assert!(!text.contains("localhost"), "{text}");
    }
    start.assert();
    none.assert();
    assert!(!scratch.target().exists());
}

#[cfg(debug_assertions)]
#[test]
fn redirect_inside_the_allowed_hosts_is_followed() {
    let scratch = Scratch::new("host-redirect-in");
    let mut other = Server::new();
    let file = other
        .mock("GET", "/file")
        .match_header("cookie", Matcher::Missing)
        .with_body("abc")
        .create();
    let mut server = Server::new();
    mock(&mut server, "/start")
        .with_status(302)
        .with_header("location", &format!("{}/file", other.url()))
        .create();
    let url = url(&server, "/start");
    let other_url = other.url();
    Get {
        http_origins: vec![&url, &other_url],
        allowed_hosts: Some(vec!["github.com", "127.0.0.1"]),
        ..get(&url, 3)
    }
    .run(&scratch.target())
    .result
    .unwrap();
    file.assert();
    assert_eq!(fs::read(scratch.target()).unwrap(), b"abc");
}

#[test]
fn an_allowed_host_still_needs_https() {
    let scratch = Scratch::new("host-https");
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let error = Get {
        http_origins: vec![],
        allowed_hosts: Some(vec!["127.0.0.1"]),
        ..get(&url, 3)
    }
    .run(&scratch.target())
    .result
    .unwrap_err();
    assert_eq!(error, DownloadError::NotHttps);
    none.assert();
}

#[test]
fn hosts_match_exactly_ignoring_case() {
    let allowed = ["GitHub.com", "release-assets.githubusercontent.com"];
    for host in ["github.com", "release-assets.githubusercontent.com"] {
        assert!(host_allowed(host, Some(&allowed)), "{host}");
    }
    for host in [
        "api.github.com",
        "github.com.example.test",
        "evilgithub.com",
        "github.co",
        "github.com.",
        "objects.githubusercontent.com",
        "githubusercontent.com",
    ] {
        assert!(!host_allowed(host, Some(&allowed)), "{host}");
    }
    assert!(!host_allowed("github.com", Some(&[])));
    assert!(host_allowed("anything.example.test", None));
}

#[test]
fn http_override_is_honoured_exactly_in_debug_builds() {
    assert_eq!(ALLOW_HTTP_OVERRIDE, cfg!(debug_assertions));
}

#[test]
fn location_resolves_as_rfc_3986_says() {
    let base = "https://a.test/dir/file?x=1";
    for (location, expected) in [
        ("https://b.test/p?q", "https://b.test/p?q"),
        ("http://b.test/p", "http://b.test/p"),
        ("//b.test:8443/p", "https://b.test:8443/p"),
        ("/p?q=2#frag", "https://a.test/p?q=2"),
        ("?q=2", "https://a.test/dir/file?q=2"),
        ("#frag", "https://a.test/dir/file?x=1"),
        ("other?q", "https://a.test/dir/other?q"),
    ] {
        assert_eq!(
            resolve(base, location).as_deref(),
            Ok(expected),
            "{location}"
        );
    }
    for location in [
        "https://user@b.test/p",
        "https://a.test@b.test/p",
        "//user:pw@b.test/p",
        "https://b test/p",
        "https://",
        "https:/p",
    ] {
        assert_eq!(
            resolve(base, location),
            Err(DownloadError::BadResponse),
            "{location}"
        );
    }
}

#[test]
fn too_little_free_space_refuses_before_any_request() {
    let scratch = Scratch::new("space");
    fs::write(scratch.part(), [1; 100]).unwrap();
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let error = Get {
        free_space: &|_| Ok(899),
        ..get(&url, 1000)
    }
    .run(&scratch.target())
    .result
    .unwrap_err();
    assert_eq!(
        error,
        DownloadError::NoSpace {
            needed: 900,
            available: 899
        }
    );
    none.assert();
    assert!(scratch.part().exists());
}

#[test]
fn unknown_free_space_refuses_before_any_request() {
    let scratch = Scratch::new("space-unknown");
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let error = Get {
        free_space: &|_| Err(io::Error::other("statfs failed")),
        ..get(&url, 1000)
    }
    .run(&scratch.target())
    .result
    .unwrap_err();
    assert_eq!(error, DownloadError::FreeSpaceUnknown);
    none.assert();
}

#[test]
fn free_space_reads_the_disk() {
    assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
}

#[test]
fn play_digest_prefers_sha256_and_accepts_both_alphabets() {
    use base64::Engine as _;
    use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
    let sha256 = [0xFB; 32];
    let sha1 = [0xFF; 20];
    let sha1_text = STANDARD.encode(sha1);
    assert_eq!(
        Digest::from_play(Some(&URL_SAFE_NO_PAD.encode(sha256)), Some(&sha1_text)),
        Ok(Digest::Sha256(sha256))
    );
    assert_eq!(
        Digest::from_play(None, Some(&sha1_text)),
        Ok(Digest::Sha1(sha1))
    );
    assert_eq!(
        Digest::from_play(
            Some(&STANDARD.encode([1; 20])),
            Some(&URL_SAFE_NO_PAD.encode(sha1))
        ),
        Ok(Digest::Sha1(sha1))
    );
}

#[test]
fn play_digest_without_a_usable_field_says_why_without_the_value() {
    use base64::Engine as _;
    let short = base64::engine::general_purpose::STANDARD.encode([0xAB; 16]);
    let error = Digest::from_play(Some("not base64!"), Some(&short)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "no usable hash: sha256 field has 11 characters, not base64; \
         signature field has 24 characters, decodes to 16 bytes"
    );
    assert!(!error.to_string().contains(&short));
    assert_eq!(
        Digest::from_play(None, None).unwrap_err().to_string(),
        "no usable hash: sha256 field absent; signature field absent"
    );
}

fn remote<'a>(
    url: &'a str,
    http_origins: &'a [&'a str],
    allowed_hosts: Option<&'a [&'a str]>,
) -> Remote<'a> {
    Remote {
        url,
        user_agent: UA,
        headers: &[("cookie", COOKIE)],
        http_origins,
        allowed_hosts,
    }
}

/// Reads `[start, start + len)` with plain http allowed to the first URL's origin.
fn ranged(url: &str, start: u64, len: u64) -> Result<RangeRead, DownloadError> {
    read_range(
        &Http::new(),
        &remote(url, &[url], None),
        start,
        len,
        &AtomicBool::new(false),
    )
}

/// A `206` answer to `bytes=<start>-<start + len - 1>` of [`body`], with the matching `Content-Range`.
#[cfg(debug_assertions)]
fn partial(server: &mut Server, path: &str, start: usize, len: usize) -> mockito::Mock {
    let body = body();
    let last = start + len - 1;
    mock(server, path)
        .match_header("range", format!("bytes={start}-{last}").as_str())
        .with_status(206)
        .with_header(
            "content-range",
            &format!("bytes {start}-{last}/{}", body.len()),
        )
        .with_body(&body[start..=last])
}

#[cfg(debug_assertions)]
#[test]
fn range_read_returns_the_bytes_asked_for_and_the_total() {
    let body = body();
    for (start, count) in [(1000, 70_000), (0, 1), (body.len() - 10, 10)] {
        let mut server = Server::new();
        let file = partial(&mut server, "/file", start, count)
            .match_header("user-agent", UA)
            .match_header("cookie", COOKIE)
            .match_header("accept-encoding", "identity")
            .create();
        let url = url(&server, "/file");
        let read = ranged(&url, start as u64, count as u64).unwrap();
        file.assert();
        assert_eq!(read.bytes, &body[start..start + count], "{start}+{count}");
        assert_eq!(read.total, len(&body));
    }
}

/// Answers one request with `head` and then nothing, holding the connection open until the client closes it.
#[cfg(debug_assertions)]
fn held_server(head: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while !request.ends_with(b"\r\n\r\n") && socket.read(&mut byte).unwrap() == 1 {
            request.push(byte[0]);
        }
        socket.write_all(head).unwrap();
        while matches!(socket.read(&mut byte), Ok(1)) {}
    });
    format!("http://{address}/file?token={TOKEN}")
}

/// The 200 announces a large body and sends none of it, so reading it would wait out the read timeout.
#[cfg(debug_assertions)]
#[test]
fn range_read_refuses_a_200_without_reading_its_body() {
    let url = held_server(b"HTTP/1.1 200 OK\r\nContent-Length: 100000000\r\n\r\n");
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(ranged(&url, 1000, 1000).map(|read| read.total)));
    let result = receiver
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the 200's body was read");
    let error = result.unwrap_err();
    assert_eq!(error, DownloadError::BadRange);
    assert_no_leak(&error);
}

#[cfg(debug_assertions)]
#[test]
fn range_read_refuses_a_content_range_other_than_the_one_asked_for() {
    let body = body();
    let total = body.len();
    for content_range in [
        format!("bytes 999-1998/{total}"),
        format!("bytes 1000-1998/{total}"),
        format!("bytes 1000-2000/{total}"),
        format!("bytes 1000-{}/{total}", total - 1),
        "bytes 1000-1999/*".to_owned(),
        "bytes 1000-1999/1500".to_owned(),
    ] {
        let mut server = Server::new();
        mock(&mut server, "/file")
            .match_header("range", "bytes=1000-1999")
            .with_status(206)
            .with_header("content-range", &content_range)
            .with_body(&body[1000..2000])
            .create();
        let url = url(&server, "/file");
        let error = ranged(&url, 1000, 1000).unwrap_err();
        assert_eq!(error, DownloadError::BadRange, "{content_range}");
        assert_no_leak(&error);
    }
}

#[test]
fn bounded_content_range_must_be_exactly_the_one_asked_for() {
    assert_eq!(
        check_bounded_range(Some("bytes 1000-1999/5000"), 1000, 1999),
        Ok(5000)
    );
    assert_eq!(
        check_bounded_range(Some("bytes 1000-1999/2000"), 1000, 1999),
        Ok(2000)
    );
    for bad in [
        None,
        Some(""),
        Some("bytes 1000-1999/1999"),
        Some("bytes 1000-1999/*"),
        Some("bytes */5000"),
        Some("bytes 999-1999/5000"),
        Some("bytes 1000-1998/5000"),
        Some("bytes 1000-4999/5000"),
        Some("bytes 1000-1999"),
        Some("items 1000-1999/5000"),
        Some("bytes +1000-1999/5000"),
        Some("bytes 1000-1999/+5000"),
        Some("bytes 1000-1999/5000 "),
        Some("bytes 01000-1999/5000"),
        Some("bytes 1000-01999/5000"),
        Some("bytes 1000-1999/05000"),
    ] {
        assert_eq!(
            check_bounded_range(bad, 1000, 1999),
            Err(DownloadError::BadRange),
            "{bad:?}"
        );
    }
}

#[test]
fn content_range_numbers_have_no_leading_zero() {
    assert_eq!(check_bounded_range(Some("bytes 0-0/1"), 0, 0), Ok(1));
    assert_eq!(
        check_content_range(Some("bytes 0-4999/5000"), 0, 5000),
        Ok(())
    );
    for (bad, offset) in [
        ("bytes 01000-4999/5000", 1000),
        ("bytes 1000-04999/5000", 1000),
        ("bytes 1000-4999/05000", 1000),
        ("bytes 00-4999/5000", 0),
    ] {
        assert_eq!(
            check_content_range(Some(bad), offset, 5000),
            Err(DownloadError::BadRange),
            "{bad}"
        );
    }
}

/// Answers one request with a correct `206` head, then sends bytes until the client closes the connection.
#[cfg(debug_assertions)]
fn endless_server(head: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while !request.ends_with(b"\r\n\r\n") && socket.read(&mut byte).unwrap() == 1 {
            request.push(byte[0]);
        }
        socket.write_all(head).unwrap();
        let chunk = [7u8; 64 * 1024];
        while socket.write_all(&chunk).is_ok() {}
    });
    format!("http://{address}/file?token={TOKEN}")
}

/// Holds at most `len` bytes plus one read in memory, however much the server sends.
#[cfg(debug_assertions)]
#[test]
fn range_read_stops_a_body_that_never_ends() {
    let url = endless_server(
        b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 1000-1999/5000\r\n\
          Connection: close\r\n\r\n",
    );
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(ranged(&url, 1000, 1000).map(|read| read.total)));
    let error = receiver
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the endless body was read on")
        .unwrap_err();
    assert!(
        matches!(error, DownloadError::SizeMismatch { expected: 1000, actual } if actual <= 1000 + 64 * 1024),
        "{error:?}"
    );
    assert_no_leak(&error);
}

#[cfg(debug_assertions)]
#[test]
fn range_read_refuses_a_short_or_long_body() {
    let body = body();
    let content_range = format!("bytes 1000-1999/{}", body.len());
    for (sent, expected) in [
        (
            999,
            DownloadError::Http(HttpError::Io(io::ErrorKind::UnexpectedEof)),
        ),
        (1001, size_mismatch(1000, 1001)),
    ] {
        let mut server = Server::new();
        mock(&mut server, "/file")
            .with_status(206)
            .with_header("content-range", &content_range)
            .with_body(&body[1000..1000 + sent])
            .create();
        let url = url(&server, "/file");
        let error = ranged(&url, 1000, 1000).unwrap_err();
        assert_eq!(error, expected, "{sent} bytes sent");
        assert_no_leak(&error);
    }
}

#[cfg(debug_assertions)]
#[test]
fn range_read_refuses_a_body_cut_short_of_its_length() {
    let mut response = b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 1000-1999/5000\r\n\
        Content-Length: 1000\r\nConnection: close\r\n\r\n"
        .to_vec();
    response.extend_from_slice(&[7; 400]);
    let url = raw_server(response);
    let error = ranged(&url, 1000, 1000).unwrap_err();
    assert!(matches!(error, DownloadError::Http(_)), "{error:?}");
    assert_no_leak(&error);
}

#[cfg(debug_assertions)]
#[test]
fn range_read_past_the_end_is_the_servers_refusal() {
    let mut server = Server::new();
    mock(&mut server, "/file")
        .match_header("range", "bytes=5000-5999")
        .with_status(416)
        .with_header("content-range", "bytes */5000")
        .create();
    let url = url(&server, "/file");
    let error = ranged(&url, 5000, 1000).unwrap_err();
    assert_eq!(error, DownloadError::Http(HttpError::Status(416)));
}

#[test]
fn empty_or_overflowing_range_sends_no_request() {
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    for (start, len) in [(0, 0), (1000, 0), (u64::MAX, 2), (1, u64::MAX)] {
        assert_eq!(
            ranged(&url, start, len).unwrap_err(),
            DownloadError::InvalidRange,
            "{start}+{len}"
        );
    }
    none.assert();
}

#[test]
fn range_read_cancelled_before_a_request_sends_none() {
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let error = read_range(
        &Http::new(),
        &remote(&url, &[&url], None),
        0,
        10,
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert_eq!(error, DownloadError::Cancelled);
    none.assert();
}

#[cfg(debug_assertions)]
#[test]
fn range_read_redirect_to_same_host_keeps_cookie_and_range() {
    let mut server = Server::new();
    mock(&mut server, "/start")
        .match_header("range", "bytes=1000-1999")
        .match_header("cookie", COOKIE)
        .with_status(302)
        .with_header("location", "/file")
        .create();
    let file = partial(&mut server, "/file", 1000, 1000)
        .match_header("cookie", COOKIE)
        .create();
    let url = url(&server, "/start");
    let read = ranged(&url, 1000, 1000).unwrap();
    file.assert();
    assert_eq!(read.bytes, &body()[1000..2000]);
}

#[cfg(debug_assertions)]
#[test]
fn range_read_redirect_to_other_host_drops_cookie_and_keeps_range() {
    let mut other = Server::new();
    let file = partial(&mut other, "/file", 1000, 1000)
        .match_header("cookie", Matcher::Missing)
        .match_header("user-agent", UA)
        .create();
    let mut server = Server::new();
    mock(&mut server, "/start")
        .with_status(302)
        .with_header("location", &format!("{}/file", other.url()))
        .create();
    let url = url(&server, "/start");
    let other_url = other.url();
    let read = read_range(
        &Http::new(),
        &remote(&url, &[&url, &other_url], Some(&["127.0.0.1"])),
        1000,
        1000,
        &AtomicBool::new(false),
    )
    .unwrap();
    file.assert();
    assert_eq!(read.bytes, &body()[1000..2000]);
}

/// As in the whole-file test, the target is the other server named `localhost`, with plain http allowed to it.
#[cfg(debug_assertions)]
#[test]
fn range_read_redirect_outside_the_allowed_hosts_sends_no_request_there() {
    let mut other = Server::new();
    let none = other.mock("GET", Matcher::Any).expect(0).create();
    let other_url = format!("http://localhost:{}", other.socket_address().port());
    let mut server = Server::new();
    let start = mock(&mut server, "/start")
        .with_status(302)
        .with_header("location", &format!("{other_url}/file?token={TOKEN}"))
        .create();
    let url = url(&server, "/start");
    let error = read_range(
        &Http::new(),
        &remote(&url, &[&url, &other_url], Some(&["127.0.0.1"])),
        0,
        10,
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(error, DownloadError::HostNotAllowed);
    assert_no_leak(&error);
    start.assert();
    none.assert();
}

#[cfg(debug_assertions)]
#[test]
fn range_read_redirect_to_plain_http_elsewhere_is_refused() {
    let mut other = Server::new();
    let none = other.mock("GET", Matcher::Any).expect(0).create();
    let mut server = Server::new();
    mock(&mut server, "/start")
        .with_status(302)
        .with_header("location", &format!("{}/file", other.url()))
        .create();
    let url = url(&server, "/start");
    let error = ranged(&url, 0, 10).unwrap_err();
    assert_eq!(error, DownloadError::NotHttps);
    assert_no_leak(&error);
    none.assert();
}

#[cfg(debug_assertions)]
#[test]
fn range_read_redirects_stop_after_five() {
    let mut server = Server::new();
    let looped = mock(&mut server, "/loop")
        .with_status(302)
        .with_header("location", "/loop")
        .expect(6)
        .create();
    let url = url(&server, "/loop");
    assert_eq!(
        ranged(&url, 0, 10).unwrap_err(),
        DownloadError::TooManyRedirects
    );
    looped.assert();
}

#[test]
fn range_read_over_plain_http_is_refused_without_an_override() {
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let error = read_range(
        &Http::new(),
        &remote(&url, &[], None),
        0,
        10,
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(error, DownloadError::NotHttps);
    assert_no_leak(&error);
    none.assert();
}

#[test]
fn range_read_first_url_outside_the_allowed_hosts_sends_no_request() {
    let mut server = Server::new();
    let none = server.mock("GET", Matcher::Any).expect(0).create();
    let url = url(&server, "/file");
    let error = read_range(
        &Http::new(),
        &remote(&url, &[&url], Some(&["github.com"])),
        0,
        10,
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(error, DownloadError::HostNotAllowed);
    assert_no_leak(&error);
    none.assert();
}
