//! Downloads one file: progress, `Range` resume, then size and hash checks (ADR-006 decisions 6 and 8). Also
//! reads one byte range of a remote file into memory ([`read_range`]).
//!
//! Bytes go to `<file>.part` next to the target, which is renamed only once size and hash match. A failed check
//! deletes the `.part`; a network error or a cancel keeps it, so the next call resumes from it. Each download holds an
//! exclusive `flock` on its `.part`, so two processes never write to the same one: the second is refused at once.
//!
//! Redirects are followed here, for whole files and ranges alike: ureq would drop the caller's headers on every
//! redirect. Those headers (Play's download cookie) are sent only while scheme, host and port stay those of the
//! first URL, as libcurl does. A caller's list of allowed hosts is checked before each request, the first URL's
//! included.
//! Errors hold no URL, header or body text, because download URLs and cookies carry tokens.

use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use ureq::http::Uri;

use crate::http::{Http, HttpError, Stream};

/// ADR-006 decision 6.
const MAX_REDIRECTS: usize = 5;

/// Only debug builds honour [`Download::http_origins`], so a release build fetches over https alone.
const ALLOW_HTTP_OVERRIDE: bool = cfg!(debug_assertions);

const BUFFER: usize = 64 * 1024;

/// The hash a downloaded file must have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Digest {
    Sha256([u8; 32]),
    Sha1([u8; 20]),
}

impl Digest {
    /// Picks the hash from Play's delivery fields (ADR-006 decision 8): `sha256` if it decodes to 32 bytes,
    /// else `signature` if it decodes to 20. Either base64 alphabet, padded or not. The error says, without
    /// the values, why neither was usable; the caller logs it and checks size only.
    pub fn from_play(sha256: Option<&str>, signature: Option<&str>) -> Result<Self, NoDigest> {
        let sha256 = match decode::<32>(sha256) {
            Ok(digest) => return Ok(Self::Sha256(digest)),
            Err(why) => why,
        };
        let signature = match decode::<20>(signature) {
            Ok(digest) => return Ok(Self::Sha1(digest)),
            Err(why) => why,
        };
        Err(NoDigest(format!(
            "no usable hash: sha256 field {sha256}; signature field {signature}"
        )))
    }
}

fn decode<const N: usize>(field: Option<&str>) -> Result<[u8; N], String> {
    let text = field.ok_or_else(|| "absent".to_owned())?;
    let standard: String = text
        .trim_end_matches('=')
        .chars()
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    let bytes = STANDARD_NO_PAD
        .decode(standard)
        .map_err(|_| format!("has {} characters, not base64", text.len()))?;
    bytes.as_slice().try_into().map_err(|_| {
        format!(
            "has {} characters, decodes to {} bytes",
            text.len(),
            bytes.len()
        )
    })
}

/// Why Play's fields gave no hash to check. Holds lengths, never the field values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoDigest(String);

impl fmt::Display for NoDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoDigest {}

/// One file to fetch.
pub struct Download<'a> {
    pub url: &'a str,
    pub user_agent: &'a str,
    /// Sent only while a redirect keeps the first URL's scheme, host and port.
    pub headers: &'a [(&'a str, &'a str)],
    /// Exact size in bytes; also what free disk space is checked against.
    pub size: u64,
    pub digest: Option<Digest>,
    /// Debug builds only: URLs whose scheme, host and port may be fetched over plain http, for a mock server
    /// behind an endpoint override. Every other hop, the first URL included, must be https.
    pub http_origins: &'a [&'a str],
    /// Hosts the first URL and every redirect may name, compared lowercase and exactly: no subdomains. `None`
    /// allows any host. Allowing a host does not allow plain http to it.
    pub allowed_hosts: Option<&'a [&'a str]>,
}

impl<'a> Download<'a> {
    fn remote(&self) -> Remote<'a> {
        Remote {
            url: self.url,
            user_agent: self.user_agent,
            headers: self.headers,
            http_origins: self.http_origins,
            allowed_hosts: self.allowed_hosts,
        }
    }
}

/// A remote file to read a range of, under the same redirect, header, host and https rules as a [`Download`].
pub struct Remote<'a> {
    pub url: &'a str,
    pub user_agent: &'a str,
    /// Sent only while a redirect keeps the first URL's scheme, host and port.
    pub headers: &'a [(&'a str, &'a str)],
    /// Debug builds only, as [`Download::http_origins`].
    pub http_origins: &'a [&'a str],
    /// As [`Download::allowed_hosts`].
    pub allowed_hosts: Option<&'a [&'a str]>,
}

/// The bytes of one range and the size of the whole file, from `Content-Range`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeRead {
    pub bytes: Vec<u8>,
    pub total: u64,
}

/// Reads bytes `[start, start + len)` of `remote` into memory. The answer must be a `206` for exactly that range
/// with exactly `len` bytes. A failed read is not retried. Setting `cancel` stops the read.
pub fn read_range(
    http: &Http,
    remote: &Remote,
    start: u64,
    len: u64,
    cancel: &AtomicBool,
) -> Result<RangeRead, DownloadError> {
    let end = start
        .checked_add(len)
        .filter(|_| len > 0)
        .ok_or(DownloadError::InvalidRange)?;
    let last = end - 1;
    let range = format!("bytes={start}-{last}");
    let mut stream = follow(http, remote, Some(&range), cancel)?;
    let total = match stream.status() {
        206 => check_bounded_range(stream.header("content-range"), start, last)?,
        // The server ignored `Range` and is sending the whole file, which may be gigabytes, so its body is left
        // unread.
        200 => return Err(DownloadError::BadRange),
        status => return Err(DownloadError::Http(HttpError::Status(status))),
    };
    let mut bytes = Vec::new();
    copy(&mut stream, &mut bytes, 0, len, &mut |_| {}, cancel)?;
    Ok(RangeRead { bytes, total })
}

/// Downloads to `target`, resuming from `<target>.part` if one exists. `progress` gets the bytes on disk so far,
/// never decreasing, the last value equal to the size. Setting `cancel` stops the download and keeps the `.part`.
/// Fails with [`DownloadError::InUse`], sending no request, while another download writes to that `.part`.
pub fn download(
    http: &Http,
    download: &Download,
    target: &Path,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<(), DownloadError> {
    let checks = Checks {
        free_space: &free_space,
    };
    run(http, download, target, progress, cancel, &checks)
}

struct Checks<'a> {
    free_space: &'a dyn Fn(&Path) -> io::Result<u64>,
}

fn run(
    http: &Http,
    download: &Download,
    target: &Path,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
    checks: &Checks,
) -> Result<(), DownloadError> {
    let mut part = PathBuf::from(target);
    part.as_mut_os_string().push(".part");
    let dir = target
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(disk)?;
    let mut part = Part::open(part)?;
    let result = fill(http, download, &mut part, dir, progress, cancel, checks)
        .and_then(|()| verify(&part.path, download))
        .and_then(|()| fs::rename(&part.path, target).map_err(disk));
    let useless = match result {
        Ok(()) => false,
        Err(DownloadError::SizeMismatch { .. } | DownloadError::HashMismatch) => true,
        Err(_) => part.len().is_ok_and(|len| len == 0),
    };
    if useless {
        let _ = fs::remove_file(&part.path);
    }
    result
}

/// The `.part` file, open for appending and locked until dropped or until the process ends. Only the holder writes to
/// it, removes it or renames it.
struct Part {
    path: PathBuf,
    file: File,
}

impl Part {
    /// Opens the `.part` at `path`, making an empty one if there is none, and takes its lock. Fails at once with
    /// [`DownloadError::InUse`] while another download holds it.
    fn open(path: PathBuf) -> Result<Self, DownloadError> {
        let id = |meta: fs::Metadata| (meta.dev(), meta.ino());
        loop {
            let file = OpenOptions::new()
                .append(true)
                .create(true)
                .open(&path)
                .map_err(disk)?;
            file.try_lock().map_err(|error| match error {
                TryLockError::WouldBlock => DownloadError::InUse,
                TryLockError::Error(error) => disk(error),
            })?;
            let locked = file.metadata().map(id).map_err(disk)?;
            // The last holder may have renamed or removed the file between the open and the lock.
            match fs::metadata(&path).map(id) {
                Ok(current) if current == locked => return Ok(Self { path, file }),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(disk(error)),
            }
        }
    }

    fn len(&self) -> Result<u64, DownloadError> {
        self.file.metadata().map(|meta| meta.len()).map_err(disk)
    }

    fn empty(&self) -> Result<(), DownloadError> {
        self.file.set_len(0).map_err(disk)
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        // Closing the file releases the lock only once no child process holds a copy of it, which one does between its
        // fork and its exec.
        let _ = self.file.unlock();
    }
}

/// Brings `part` to the download's size, from the bytes it has.
fn fill(
    http: &Http,
    download: &Download,
    part: &mut Part,
    dir: &Path,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
    checks: &Checks,
) -> Result<(), DownloadError> {
    let mut have = part.len()?;
    if have > download.size {
        part.empty()?;
        have = 0;
    }
    if have == download.size {
        progress(have);
        return Ok(());
    }
    let needed = download.size - have;
    let available = (checks.free_space)(dir).map_err(|_| DownloadError::FreeSpaceUnknown)?;
    if available < needed {
        return Err(DownloadError::NoSpace { needed, available });
    }
    let result = fetch(http, download, part, have, progress, cancel);
    // Asking for the same range again would fail the same way, so start again without one.
    let range_refused = matches!(
        result,
        Err(DownloadError::BadRange | DownloadError::Http(HttpError::Status(416)))
    );
    if have > 0 && range_refused {
        part.empty()?;
        return fetch(http, download, part, 0, progress, cancel);
    }
    result
}

fn fetch(
    http: &Http,
    download: &Download,
    part: &mut Part,
    offset: u64,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<(), DownloadError> {
    let range = (offset > 0).then(|| format!("bytes={offset}-"));
    let mut stream = follow(http, &download.remote(), range.as_deref(), cancel)?;
    let start = match stream.status() {
        206 if offset > 0 => {
            check_content_range(stream.header("content-range"), offset, download.size)?;
            offset
        }
        200 => {
            let length = stream.header("content-length").and_then(|v| v.parse().ok());
            if let Some(actual) = length.filter(|length| *length != download.size) {
                return Err(size_mismatch(download.size, actual));
            }
            part.empty()?;
            0
        }
        status => return Err(DownloadError::Http(HttpError::Status(status))),
    };
    copy(
        &mut stream,
        &mut part.file,
        start,
        download.size,
        progress,
        cancel,
    )
}

/// GETs `remote.url` and each redirect in turn, and returns the first answer that is not a redirect, its body
/// unread. `range` goes on every request; the caller's headers only on those to the first URL's origin.
fn follow(
    http: &Http,
    remote: &Remote,
    range: Option<&str>,
    cancel: &AtomicBool,
) -> Result<Stream, DownloadError> {
    let first = origin(remote.url)?;
    let http_origins = if ALLOW_HTTP_OVERRIDE {
        remote
            .http_origins
            .iter()
            .map(|url| origin(url))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };
    let mut url = remote.url.to_owned();
    for _ in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let here = origin(&url)?;
        if !host_allowed(&here.1, remote.allowed_hosts) {
            return Err(DownloadError::HostNotAllowed);
        }
        if here.0 != "https" && !http_origins.contains(&here) {
            return Err(DownloadError::NotHttps);
        }
        let mut headers = vec![
            ("user-agent", remote.user_agent),
            ("accept-encoding", "identity"),
        ];
        if let Some(range) = range {
            headers.push(("range", range));
        }
        if here == first {
            headers.extend_from_slice(remote.headers);
        }
        let stream = http
            .get_stream(&url, &headers)
            .map_err(DownloadError::Http)?;
        if !(300..=399).contains(&stream.status()) {
            return Ok(stream);
        }
        let location = stream
            .header("location")
            .ok_or(DownloadError::BadResponse)?;
        url = resolve(&url, location)?;
    }
    Err(DownloadError::TooManyRedirects)
}

/// `host` is already lowercase, as [`origin`] gives it.
fn host_allowed(host: &str, allowed: Option<&[&str]>) -> bool {
    allowed.is_none_or(|allowed| allowed.iter().any(|entry| entry.eq_ignore_ascii_case(host)))
}

/// Accepts only `Content-Range: bytes <offset>-<size - 1>/<size>`, every number plain digits.
fn check_content_range(value: Option<&str>, offset: u64, size: u64) -> Result<(), DownloadError> {
    let (span, total) = content_range(value)?;
    if total != size {
        return Err(size_mismatch(size, total));
    }
    if !span_is(span, offset, size.checked_sub(1)) {
        return Err(DownloadError::BadRange);
    }
    Ok(())
}

/// Accepts only `Content-Range: bytes <start>-<last>/<total>` with `total` past `last`, every number plain digits,
/// and returns `total`.
fn check_bounded_range(value: Option<&str>, start: u64, last: u64) -> Result<u64, DownloadError> {
    let (span, total) = content_range(value)?;
    if !span_is(span, start, Some(last)) || total <= last {
        return Err(DownloadError::BadRange);
    }
    Ok(total)
}

/// Splits `bytes <span>/<total>`, `total` plain digits.
fn content_range(value: Option<&str>) -> Result<(&str, u64), DownloadError> {
    let (span, total) = value
        .and_then(|value| value.strip_prefix("bytes "))
        .and_then(|value| value.split_once('/'))
        .ok_or(DownloadError::BadRange)?;
    let total = digits(total).ok_or(DownloadError::BadRange)?;
    Ok((span, total))
}

fn span_is(span: &str, first: u64, last: Option<u64>) -> bool {
    span.split_once('-')
        .is_some_and(|(start, end)| digits(start) == Some(first) && digits(end) == last)
}

/// A `Content-Range` number: ASCII digits, no sign, and no leading zero unless the number is 0.
fn digits(text: &str) -> Option<u64> {
    let all_digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let leading_zero = text.len() > 1 && text.starts_with('0');
    (all_digits && !leading_zero)
        .then(|| text.parse().ok())
        .flatten()
}

fn copy(
    stream: &mut Stream,
    file: &mut dyn Write,
    mut done: u64,
    size: u64,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<(), DownloadError> {
    progress(done);
    let mut body = stream.body();
    let mut buffer = vec![0; BUFFER];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let read = match body.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(DownloadError::Http(HttpError::from_io(error))),
        };
        done += read as u64;
        if done > size {
            return Err(size_mismatch(size, done));
        }
        file.write_all(&buffer[..read]).map_err(disk)?;
        progress(done);
    }
    if done < size {
        return Err(DownloadError::Http(HttpError::Io(
            io::ErrorKind::UnexpectedEof,
        )));
    }
    Ok(())
}

fn verify(part: &Path, download: &Download) -> Result<(), DownloadError> {
    let actual = fs::metadata(part).map_err(disk)?.len();
    if actual != download.size {
        return Err(size_mismatch(download.size, actual));
    }
    let matches = match download.digest {
        None => true,
        Some(Digest::Sha256(expected)) => hash::<sha2::Sha256>(part)? == expected,
        Some(Digest::Sha1(expected)) => hash::<sha1::Sha1>(part)? == expected,
    };
    if matches {
        Ok(())
    } else {
        Err(DownloadError::HashMismatch)
    }
}

fn hash<D: sha2::Digest>(path: &Path) -> Result<Vec<u8>, DownloadError> {
    let mut file = File::open(path).map_err(disk)?;
    let mut hasher = D::new();
    let mut buffer = vec![0; BUFFER];
    loop {
        match file.read(&mut buffer).map_err(disk)? {
            0 => return Ok(hasher.finalize().to_vec()),
            read => hasher.update(&buffer[..read]),
        }
    }
}

/// Lowercase scheme and host, and the port with the scheme's default filled in.
fn origin(url: &str) -> Result<(String, String, u16), DownloadError> {
    let invalid = || DownloadError::Http(HttpError::InvalidUrl);
    let uri: Uri = url.parse().map_err(|_| invalid())?;
    let scheme = uri.scheme_str().ok_or_else(invalid)?.to_ascii_lowercase();
    let host = uri.host().ok_or_else(invalid)?.to_ascii_lowercase();
    let port = uri
        .port_u16()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });
    Ok((scheme, host, port))
}

/// Resolves a `Location` value against the URL that sent it (RFC 3986 section 5.2, without dot-segment removal).
/// The fragment is dropped, as it is never sent. A result that does not parse, has no host or carries userinfo is
/// refused, so a malformed absolute URL is never read as a path on the first host.
fn resolve(base: &str, location: &str) -> Result<String, DownloadError> {
    let bad = || DownloadError::BadResponse;
    let location = location.split('#').next().unwrap_or_default();
    let base: Uri = base.parse().map_err(|_| bad())?;
    let scheme = base.scheme_str().ok_or_else(bad)?;
    let authority = base.authority().ok_or_else(bad)?;
    let path = base.path();
    let resolved = if has_scheme(location) {
        location.to_owned()
    } else if location.starts_with("//") {
        format!("{scheme}:{location}")
    } else if location.starts_with('/') {
        format!("{scheme}://{authority}{location}")
    } else if location.is_empty() {
        let query = base
            .query()
            .map(|query| format!("?{query}"))
            .unwrap_or_default();
        format!("{scheme}://{authority}{path}{query}")
    } else if location.starts_with('?') {
        format!("{scheme}://{authority}{path}{location}")
    } else {
        let dir = &path[..=path.rfind('/').unwrap_or(0)];
        format!("{scheme}://{authority}{dir}{location}")
    };
    let uri: Uri = resolved.parse().map_err(|_| bad())?;
    match uri.authority() {
        Some(authority) if !authority.as_str().contains('@') && !authority.host().is_empty() => {
            Ok(resolved)
        }
        _ => Err(bad()),
    }
}

/// RFC 3986 `scheme ":"`: a letter, then letters, digits, `+`, `-` or `.`.
fn has_scheme(reference: &str) -> bool {
    reference.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

/// Bytes this user may still write on the volume holding `dir`.
fn free_space(dir: &Path) -> io::Result<u64> {
    let stat = rustix::fs::statfs(dir)?;
    Ok(stat.f_bavail.saturating_mul(u64::from(stat.f_bsize)))
}

fn disk(error: io::Error) -> DownloadError {
    DownloadError::Disk(error.kind())
}

fn size_mismatch(expected: u64, actual: u64) -> DownloadError {
    DownloadError::SizeMismatch { expected, actual }
}

/// Why a download failed. Holds no URL, header or body text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DownloadError {
    Http(HttpError),
    /// The URL, or a redirect, is not `https` in a release build.
    NotHttps,
    /// The URL, or a redirect, names a host outside the caller's allowed list.
    HostNotAllowed,
    TooManyRedirects,
    /// A redirect without a usable `Location`.
    BadResponse,
    /// A `206` whose `Content-Range` is not the range asked for, or a `200` to a [`read_range`].
    BadRange,
    /// A [`read_range`] of no bytes, or one ending past the largest offset a `u64` holds.
    InvalidRange,
    NoSpace {
        needed: u64,
        available: u64,
    },
    SizeMismatch {
        expected: u64,
        actual: u64,
    },
    HashMismatch,
    FreeSpaceUnknown,
    /// Another bmac downloads the same file or, from [`crate::install`], the same version.
    InUse,
    /// Reading or writing the `.part` file, or renaming it, failed.
    Disk(io::ErrorKind),
    Cancelled,
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(error) => write!(f, "the download failed: {error}"),
            Self::NotHttps => f.write_str("the download address is not https"),
            Self::HostNotAllowed => {
                f.write_str("the download address is not on a server bmac downloads from")
            }
            Self::TooManyRedirects => f.write_str("the download was redirected too many times"),
            Self::BadResponse => f.write_str("the download server sent an invalid response"),
            Self::NoSpace { needed, available } => write!(
                f,
                "not enough free disk space: {needed} bytes needed, {available} available"
            ),
            Self::SizeMismatch { expected, actual } => write!(
                f,
                "size check failed: expected {expected} bytes, got {actual}"
            ),
            Self::HashMismatch => {
                f.write_str("hash check failed: the file is not the expected one")
            }
            Self::Disk(kind) => write!(f, "could not write the download: {kind}"),
            Self::BadRange => f.write_str("the download server sent a different part of the file"),
            Self::InvalidRange => {
                f.write_str("the part of the file asked for is empty or too large")
            }
            Self::FreeSpaceUnknown => f.write_str("could not read the free disk space"),
            Self::InUse => f.write_str(
                "another bmac is already downloading it; try again once it has finished",
            ),
            Self::Cancelled => f.write_str("the download was cancelled"),
        }
    }
}

impl std::error::Error for DownloadError {}

#[cfg(test)]
mod tests;
