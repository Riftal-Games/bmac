use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;
use crate::apk::fixture::{self, Patch};

const ENTRY: &str = "lib/arm64-v8a/libexample.so";
const UNLIMITED: u64 = u64::MAX;

/// A zip held in memory that counts the bytes and requests read from it.
struct Memory {
    bytes: Vec<u8>,
    read: u64,
    requests: Vec<(u64, u64)>,
}

impl Memory {
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            read: 0,
            requests: Vec::new(),
        }
    }
}

impl RangeSource for Memory {
    fn size(&mut self, cancel: &AtomicBool) -> Result<u64, RemoteZipError> {
        check(cancel)?;
        Ok(self.bytes.len() as u64)
    }

    fn read(
        &mut self,
        start: u64,
        len: u64,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, RemoteZipError> {
        check(cancel)?;
        assert!(len > 0, "a read of no bytes");
        let end = start
            .checked_add(len)
            .filter(|end| *end <= self.bytes.len() as u64)
            .ok_or(RemoteZipError::Read(DownloadError::InvalidRange))?;
        self.read += len;
        self.requests.push((start, len));
        Ok(self.bytes[start as usize..end as usize].to_vec())
    }
}

/// A folder of its own under the system temp folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("bmac-remote-zip-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn target(&self) -> PathBuf {
        self.0.join("out").join("libexample.so")
    }

    fn part(&self) -> PathBuf {
        self.0.join("out").join("libexample.so.part")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Bytes that deflate barely shrinks, from a fixed xorshift sequence.
fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect()
}

/// Bytes that deflate shrinks a lot.
fn text(len: usize) -> Vec<u8> {
    b"the quick brown fox jumps over the lazy dog. "
        .iter()
        .copied()
        .cycle()
        .take(len)
        .collect()
}

/// A zip with the given entries, each stored or deflated as given, in the given order.
fn zip_with(entries: &[(&str, &[u8], CompressionMethod)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes, method) in entries {
        let options = SimpleFileOptions::default()
            .compression_method(*method)
            .large_file(false);
        writer.start_file(*name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn set_u32(zip: &mut [u8], at: usize, value: u32) {
    zip[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// The end record of a zip with no comment.
fn end(zip: &[u8]) -> usize {
    zip.len() - END_RECORD
}

/// The central header of the entry `name`.
fn central(zip: &[u8], name: &str) -> usize {
    let end = end(zip);
    let mut at = u32_at(zip, end + 16) as usize;
    for _ in 0..u16_at(zip, end + 10) {
        let name_len = usize::from(u16_at(zip, at + 28));
        if &zip[at + 46..at + 46 + name_len] == name.as_bytes() {
            return at;
        }
        at += 46 + name_len + usize::from(u16_at(zip, at + 30)) + usize::from(u16_at(zip, at + 32));
    }
    panic!("no fixture entry named {name:?}");
}

/// The local header of the entry `name`.
fn local(zip: &[u8], name: &str) -> usize {
    u32_at(zip, central(zip, name) + 42) as usize
}

fn compressed_size(zip: &[u8], name: &str) -> u64 {
    u64::from(u32_at(zip, central(zip, name) + 20))
}

struct Run {
    result: Result<u64, RemoteZipError>,
    progress: Vec<u64>,
    read: u64,
}

fn run(zip: Vec<u8>, name: &str, max_size: u64, scratch: &Scratch) -> Run {
    let mut source = Memory::new(zip);
    let mut progress = Vec::new();
    let result = extract_entry(
        &mut source,
        name,
        max_size,
        &scratch.target(),
        &mut |done| progress.push(done),
        &AtomicBool::new(false),
    );
    Run {
        result,
        progress,
        read: source.read,
    }
}

/// Runs a refusal: neither the target nor the `.part` is left, and the error says nothing of the entry's name.
fn refused(zip: Vec<u8>, max_size: u64, test: &str) -> (RemoteZipError, u64) {
    let scratch = Scratch::new(test);
    let run = run(zip, ENTRY, max_size, &scratch);
    let error = run.result.unwrap_err();
    assert!(!scratch.target().exists(), "{test}: target written");
    assert!(!scratch.part().exists(), "{test}: .part left");
    for text in [error.to_string(), format!("{error:?}")] {
        for name in [ENTRY, "libexample", "padding", "arm64"] {
            assert!(!text.contains(name), "{test}: {name:?} in {text}");
        }
    }
    (error, run.read)
}

fn assert_written(scratch: &Scratch, run: &Run, expected: &[u8]) {
    assert_eq!(run.result, Ok(expected.len() as u64));
    assert_eq!(fs::read(scratch.target()).unwrap(), expected);
    assert!(!scratch.part().exists());
    assert_eq!(run.progress.first(), Some(&0));
    assert_eq!(run.progress.last(), Some(&(expected.len() as u64)));
    assert!(run.progress.windows(2).all(|pair| pair[0] <= pair[1]));
}

#[test]
fn a_stored_entry_is_written() {
    let scratch = Scratch::new("stored");
    let data = noise(200_000);
    let zip = zip_with(&[
        (
            "AndroidManifest.xml",
            b"manifest",
            CompressionMethod::Deflated,
        ),
        (ENTRY, &data, CompressionMethod::Stored),
        (
            "lib/arm64-v8a/libother.so",
            &noise(1000),
            CompressionMethod::Stored,
        ),
    ]);
    let run = run(zip, ENTRY, UNLIMITED, &scratch);
    assert_written(&scratch, &run, &data);
}

#[test]
fn a_deflated_fixture_entry_is_written() {
    let scratch = Scratch::new("deflated");
    let data = text(300_000);
    let zip = fixture::zip(&[
        ("AndroidManifest.xml", b"manifest"),
        (ENTRY, &data),
        ("assets/other.txt", b"other"),
    ]);
    assert!(compressed_size(&zip, ENTRY) < data.len() as u64 / 10);
    let run = run(zip, ENTRY, UNLIMITED, &scratch);
    assert_written(&scratch, &run, &data);
}

#[test]
fn a_deflated_entry_over_several_reads_is_written() {
    let scratch = Scratch::new("deflated-chunks");
    let data = noise(2_500_000);
    let zip = fixture::zip(&[(ENTRY, &data)]);
    assert!(compressed_size(&zip, ENTRY) > 2 * CHUNK);
    let run = run(zip, ENTRY, UNLIMITED, &scratch);
    assert_written(&scratch, &run, &data);
}

#[test]
fn an_empty_entry_is_written() {
    let scratch = Scratch::new("empty");
    for method in [CompressionMethod::Stored, CompressionMethod::Deflated] {
        let zip = zip_with(&[(ENTRY, b"", method)]);
        let run = run(zip, ENTRY, UNLIMITED, &scratch);
        assert_written(&scratch, &run, b"");
    }
}

#[test]
fn a_stale_part_is_replaced() {
    let scratch = Scratch::new("stale-part");
    fs::create_dir_all(scratch.part().parent().unwrap()).unwrap();
    fs::write(scratch.part(), noise(500_000)).unwrap();
    let data = text(1000);
    let run = run(fixture::zip(&[(ENTRY, &data)]), ENTRY, UNLIMITED, &scratch);
    assert_written(&scratch, &run, &data);
}

#[test]
fn a_zip_with_a_comment_is_read() {
    let scratch = Scratch::new("comment");
    let data = text(5000);
    let mut zip = fixture::zip(&[(ENTRY, &data)]);
    let comment = vec![b'c'; 1000];
    let at = end(&zip);
    zip[at + 20..at + 22].copy_from_slice(&(comment.len() as u16).to_le_bytes());
    zip.extend_from_slice(&comment);
    let run = run(zip, ENTRY, UNLIMITED, &scratch);
    assert_written(&scratch, &run, &data);
}

/// The longest comment there is puts the central directory before the 64 KiB tail, so it takes a read of its own.
#[test]
fn a_central_directory_outside_the_tail_is_read_on_its_own() {
    let scratch = Scratch::new("directory-read");
    let data = text(5000);
    let mut zip = fixture::zip(&[(ENTRY, &data)]);
    let at = end(&zip);
    let directory = u64::from(u32_at(&zip, at + 16));
    zip[at + 20..at + 22].copy_from_slice(&u16::MAX.to_le_bytes());
    zip.extend_from_slice(&vec![b'c'; MAX_COMMENT]);
    let tail_start = (zip.len() - END_RECORD - MAX_COMMENT) as u64;
    assert!(directory < tail_start);
    let mut source = Memory::new(zip);
    let result = extract_entry(
        &mut source,
        ENTRY,
        UNLIMITED,
        &scratch.target(),
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert_eq!(result, Ok(data.len() as u64));
    assert_eq!(fs::read(scratch.target()).unwrap(), data);
    assert!(
        source.requests.iter().any(|(start, _)| *start == directory),
        "{:?}",
        source.requests
    );
}

/// A writer that streams sets flag bit 3 and leaves the local CRC and sizes zero; the central header has them.
#[test]
fn an_entry_with_a_data_descriptor_is_written() {
    let scratch = Scratch::new("data-descriptor");
    let data = text(50_000);
    let mut zip = fixture::zip(&[(ENTRY, &data)]);
    let central = central(&zip, ENTRY);
    let local = local(&zip, ENTRY);
    zip[central + 8] |= 1 << 3;
    zip[local + 6] |= 1 << 3;
    for field in [14, 18, 22] {
        set_u32(&mut zip, local + field, 0);
    }
    let run = run(zip, ENTRY, UNLIMITED, &scratch);
    assert_written(&scratch, &run, &data);
}

/// A change to a fixture zip's bytes, for a table of refusals.
type Damage = fn(&mut [u8]);

#[test]
fn a_local_header_that_differs_from_the_central_one_is_refused() {
    let data = text(50_000);
    let cases: [(&str, Damage); 4] = [
        // Without a data descriptor the local CRC must be the central one.
        ("local-crc", |zip| set_u32(zip, local(zip, ENTRY) + 14, 0)),
        ("local-method", |zip| zip[local(zip, ENTRY) + 8] = 0),
        ("local-compressed", |zip| {
            let at = local(zip, ENTRY) + 18;
            set_u32(zip, at, u32_at(zip, at) + 1);
        }),
        ("local-uncompressed", |zip| {
            let at = local(zip, ENTRY) + 22;
            set_u32(zip, at, u32_at(zip, at) - 1);
        }),
    ];
    for (test, damage) in cases {
        let mut zip = fixture::zip(&[(ENTRY, &data)]);
        damage(&mut zip);
        assert_eq!(
            refused(zip, UNLIMITED, test).0,
            RemoteZipError::Damaged,
            "{test}"
        );
    }
}

#[test]
fn a_multi_disk_zip_is_refused() {
    let cases: [(&str, Damage); 4] = [
        ("this-disk", |zip| zip[end(zip) + 4] = 1),
        ("directory-disk", |zip| zip[end(zip) + 6] = 1),
        ("disk-entries", |zip| zip[end(zip) + 8] -= 1),
        ("entry-disk", |zip| zip[central(zip, ENTRY) + 34] = 1),
    ];
    for (test, damage) in cases {
        let mut zip = fixture::zip(&[("assets/other.txt", b"other"), (ENTRY, &text(1000))]);
        damage(&mut zip);
        assert_eq!(
            refused(zip, UNLIMITED, test).0,
            RemoteZipError::Damaged,
            "{test}"
        );
    }
}

/// Bytes between the last central header and the end record, counted in the directory's size.
#[test]
fn a_central_directory_with_bytes_left_over_is_refused() {
    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    let at = end(&zip);
    let size = u32_at(&zip, at + 12);
    set_u32(&mut zip, at + 12, size + 46);
    zip.splice(at..at, [0u8; 46]);
    assert_eq!(
        refused(zip, UNLIMITED, "directory-left-over").0,
        RemoteZipError::Damaged
    );
}

/// 20 MB of padding before or after the entry: what is read is the entry's data and at most 128 KiB more.
#[test]
fn the_transfer_is_the_entry_and_little_more() {
    let padding = vec![0u8; 20_000_000];
    let data = noise(1_500_000);
    let cases = [
        (
            CompressionMethod::Stored,
            vec![
                ("padding.bin", &padding[..], CompressionMethod::Stored),
                (ENTRY, &data[..], CompressionMethod::Stored),
            ],
        ),
        (
            CompressionMethod::Deflated,
            vec![
                (ENTRY, &data[..], CompressionMethod::Deflated),
                ("padding.bin", &padding[..], CompressionMethod::Stored),
            ],
        ),
    ];
    for (method, entries) in cases {
        let scratch = Scratch::new(&format!("transfer-{method:?}"));
        let zip = zip_with(&entries);
        assert!(zip.len() > 21_000_000);
        let compressed = compressed_size(&zip, ENTRY);
        let run = run(zip, ENTRY, UNLIMITED, &scratch);
        assert_written(&scratch, &run, &data);
        assert!(
            run.read <= compressed + 128 * 1024,
            "{method:?}: read {} bytes for an entry of {compressed}",
            run.read
        );
    }
}

#[test]
fn zip64_is_refused() {
    let data = text(1000);
    let mut zip = fixture::zip(&[(ENTRY, &data)]);
    let at = end(&zip);
    set_u32(&mut zip, at + 16, u32::MAX);
    assert_eq!(
        refused(zip, UNLIMITED, "zip64-end").0,
        RemoteZipError::Zip64
    );

    let mut zip = fixture::zip(&[(ENTRY, &data)]);
    fixture::patch_entry(&mut zip, ENTRY, Patch::DeclaredSize(u32::MAX));
    assert_eq!(
        refused(zip, UNLIMITED, "zip64-entry").0,
        RemoteZipError::Zip64
    );

    // A zip64 locator right before the end record, as a zip64 writer puts it.
    let mut zip = fixture::zip(&[(ENTRY, &data)]);
    let at = end(&zip);
    let mut locator = vec![0u8; ZIP64_LOCATOR];
    locator[..4].copy_from_slice(&ZIP64_LOCATOR_SIGNATURE.to_le_bytes());
    zip.splice(at..at, locator);
    assert_eq!(
        refused(zip, UNLIMITED, "zip64-locator").0,
        RemoteZipError::Zip64
    );
}

#[test]
fn an_encrypted_entry_is_refused() {
    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    fixture::patch_entry(&mut zip, ENTRY, Patch::Encrypted);
    assert_eq!(
        refused(zip, UNLIMITED, "encrypted").0,
        RemoteZipError::Encrypted
    );
}

#[test]
fn an_entry_over_the_limit_is_refused_before_its_data_is_read() {
    let data = noise(1_000_000);
    let zip = zip_with(&[(ENTRY, &data, CompressionMethod::Stored)]);
    let (error, read) = refused(zip, 999_999, "too-large");
    assert_eq!(
        error,
        RemoteZipError::TooLarge {
            size: 1_000_000,
            limit: 999_999
        }
    );
    assert!(
        read <= (END_RECORD + MAX_COMMENT) as u64,
        "read {read} bytes"
    );
}

#[test]
fn a_central_directory_over_4_mib_is_refused_before_it_is_read() {
    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    let at = end(&zip);
    set_u32(&mut zip, at + 12, (4 << 20) + 1);
    set_u32(&mut zip, at + 16, 0);
    let (error, read) = refused(zip, UNLIMITED, "directory-too-large");
    assert_eq!(
        error,
        RemoteZipError::CentralDirectoryTooLarge {
            size: (4 << 20) + 1,
            limit: MAX_CENTRAL_DIRECTORY
        }
    );
    assert!(
        read <= (END_RECORD + MAX_COMMENT) as u64,
        "read {read} bytes"
    );
}

#[test]
fn a_local_name_that_differs_from_the_central_one_is_refused() {
    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    let at = local(&zip, ENTRY) + LOCAL_HEADER;
    zip[at] = b'L';
    assert_eq!(
        refused(zip, UNLIMITED, "local-name").0,
        RemoteZipError::NameMismatch
    );

    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    let at = local(&zip, ENTRY) + 26;
    zip[at] -= 1;
    assert_eq!(
        refused(zip, UNLIMITED, "local-name-length").0,
        RemoteZipError::NameMismatch
    );
}

#[test]
fn a_missing_or_repeated_entry_is_refused() {
    let zip = fixture::zip(&[("lib/arm64-v8a/libother.so", &text(1000))]);
    assert_eq!(
        refused(zip, UNLIMITED, "missing").0,
        RemoteZipError::NoEntry
    );

    let other = "lib/arm64-v8a/libexampla.so";
    let mut zip = fixture::zip(&[(ENTRY, &text(1000)), (other, &text(1000))]);
    fixture::patch_entry(&mut zip, other, Patch::Rename(ENTRY.as_bytes()));
    assert_eq!(
        refused(zip, UNLIMITED, "repeated").0,
        RemoteZipError::DuplicateEntry
    );
}

#[test]
fn another_compression_method_is_refused() {
    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    fixture::patch_entry(&mut zip, ENTRY, Patch::Method(12));
    assert_eq!(
        refused(zip, UNLIMITED, "method").0,
        RemoteZipError::Compression
    );
}

#[test]
fn data_that_is_not_the_declared_size_is_refused() {
    let data = text(100_000);
    for (declared, test) in [(99_999, "size-short"), (100_001, "size-long")] {
        let mut zip = fixture::zip(&[(ENTRY, &data)]);
        fixture::patch_entry(&mut zip, ENTRY, Patch::DeclaredSize(declared));
        assert_eq!(
            refused(zip, UNLIMITED, test).0,
            RemoteZipError::SizeMismatch,
            "{test}"
        );
    }
}

#[test]
fn a_checksum_that_does_not_match_is_refused() {
    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    let central = central(&zip, ENTRY);
    let local = local(&zip, ENTRY);
    let crc = u32_at(&zip, central + 16) ^ 1;
    set_u32(&mut zip, central + 16, crc);
    set_u32(&mut zip, local + 14, crc);
    assert_eq!(
        refused(zip, UNLIMITED, "crc").0,
        RemoteZipError::CrcMismatch
    );
}

#[test]
fn damaged_deflate_data_is_refused_and_its_part_removed() {
    let mut zip = fixture::zip(&[(ENTRY, &noise(300_000))]);
    let local = local(&zip, ENTRY);
    let data = local + LOCAL_HEADER + ENTRY.len() + usize::from(u16_at(&zip, local + 28));
    zip[data..data + 1000].fill(0xff);
    assert_eq!(
        refused(zip, UNLIMITED, "damaged-data").0,
        RemoteZipError::Damaged
    );
}

#[test]
fn offsets_outside_the_file_are_refused() {
    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    let central = central(&zip, ENTRY);
    set_u32(&mut zip, central + 42, 0x7fff_0000);
    assert_eq!(
        refused(zip, UNLIMITED, "local-offset").0,
        RemoteZipError::Damaged
    );

    let mut zip = fixture::zip(&[(ENTRY, &text(1000))]);
    let at = end(&zip);
    zip[at + 10] = 200;
    zip[at + 8] = 200;
    assert_eq!(
        refused(zip, UNLIMITED, "entry-count").0,
        RemoteZipError::Damaged
    );
}

#[test]
fn a_file_that_is_not_a_zip_is_refused() {
    assert_eq!(
        refused(noise(100_000), UNLIMITED, "noise").0,
        RemoteZipError::NotAZip
    );
    assert_eq!(
        refused(b"PK".to_vec(), UNLIMITED, "tiny").0,
        RemoteZipError::NotAZip
    );
}

#[test]
fn a_cancel_during_the_data_removes_the_part() {
    let scratch = Scratch::new("cancel");
    let data = noise(3_500_000);
    let mut source = Memory::new(zip_with(&[(ENTRY, &data, CompressionMethod::Stored)]));
    let cancel = AtomicBool::new(false);
    let mut part_seen = false;
    let part = scratch.part();
    let result = extract_entry(
        &mut source,
        ENTRY,
        UNLIMITED,
        &scratch.target(),
        &mut |done| {
            if done > 0 {
                part_seen = part.exists();
                cancel.store(true, Ordering::Relaxed);
            }
        },
        &cancel,
    );
    assert_eq!(result, Err(RemoteZipError::Cancelled));
    assert!(part_seen, "no .part while writing");
    assert!(!scratch.part().exists());
    assert!(!scratch.target().exists());
    assert!(source.read < 2 * CHUNK, "read {} bytes", source.read);
}

#[test]
fn a_cancel_before_the_start_reads_nothing() {
    let scratch = Scratch::new("cancel-first");
    let mut source = Memory::new(fixture::zip(&[(ENTRY, &text(1000))]));
    let result = extract_entry(
        &mut source,
        ENTRY,
        UNLIMITED,
        &scratch.target(),
        &mut |_| {},
        &AtomicBool::new(true),
    );
    assert_eq!(result, Err(RemoteZipError::Cancelled));
    assert!(source.requests.is_empty());
    assert!(!scratch.target().exists());
}

#[test]
fn a_target_folder_that_cannot_be_made_is_a_disk_error() {
    let scratch = Scratch::new("disk");
    fs::write(scratch.0.join("out"), b"a file where the folder goes").unwrap();
    let run = run(
        fixture::zip(&[(ENTRY, &text(1000))]),
        ENTRY,
        UNLIMITED,
        &scratch,
    );
    assert!(
        matches!(run.result, Err(RemoteZipError::Disk(_))),
        "{:?}",
        run.result
    );
}

// These serve the zip from a plain-http mock server, which only the debug-only http override allows. Release test
// builds leave them out.
#[cfg(debug_assertions)]
mod http {
    use std::sync::Arc;

    use mockito::{Matcher, Server};

    use super::*;

    const COOKIE: &str = "DownloadAuth=s3cr3t-cookie";

    /// Answers `Range` requests matching `range` for `/split.apk` with a `206` holding those bytes of `zip`. The
    /// `Content-Range` total is `total(zip.len())`. The mock is not created yet.
    fn serve(
        server: &mut Server,
        zip: Vec<u8>,
        range: Matcher,
        total: fn(usize) -> usize,
    ) -> mockito::Mock {
        let zip = Arc::new(zip);
        let body = Arc::clone(&zip);
        server
            .mock("GET", "/split.apk")
            .match_header("range", range)
            .match_header("cookie", COOKIE)
            .with_status(206)
            .with_header_from_request("content-range", move |request| {
                let (start, last) = asked(request);
                format!("bytes {start}-{last}/{}", total(zip.len()))
            })
            .with_body_from_request(move |request| {
                let (start, last) = asked(request);
                body[start..=last].to_vec()
            })
    }

    fn asked(request: &mockito::Request) -> (usize, usize) {
        let value = request.header("range")[0].to_str().unwrap().to_owned();
        let (start, last) = value
            .strip_prefix("bytes=")
            .and_then(|span| span.split_once('-'))
            .unwrap();
        (start.parse().unwrap(), last.parse().unwrap())
    }

    fn extract(server: &Server, target: &Path) -> Result<u64, RemoteZipError> {
        let url = format!("{}/split.apk", server.url());
        let remote = Remote {
            url: &url,
            user_agent: "bmac-test",
            headers: &[("cookie", COOKIE)],
            http_origins: &[&url],
            allowed_hosts: None,
        };
        let http = Http::new();
        let mut source = HttpSource::new(&http, &remote);
        extract_entry(
            &mut source,
            ENTRY,
            UNLIMITED,
            target,
            &mut |_| {},
            &AtomicBool::new(false),
        )
    }

    #[test]
    fn the_entry_is_read_over_http_by_ranges_only() {
        let scratch = Scratch::new("http");
        let data = noise(1_200_000);
        let zip = fixture::zip(&[
            ("assets/padding.bin", &noise(300_000)),
            (ENTRY, &data),
            ("assets/other.txt", b"other"),
        ]);
        let mut server = Server::new();
        let ranged = serve(
            &mut server,
            zip,
            Matcher::Regex(r"^bytes=\d+-\d+$".to_owned()),
            |len| len,
        )
        .expect_at_least(4)
        .create();
        let unranged = server
            .mock("GET", Matcher::Any)
            .match_header("range", Matcher::Missing)
            .expect(0)
            .create();
        assert_eq!(extract(&server, &scratch.target()), Ok(data.len() as u64));
        assert_eq!(fs::read(scratch.target()).unwrap(), data);
        ranged.assert();
        unranged.assert();
    }

    #[test]
    fn a_file_whose_size_changes_between_reads_is_refused() {
        let scratch = Scratch::new("http-changed");
        let zip = fixture::zip(&[(ENTRY, &text(1000))]);
        let mut server = Server::new();
        // The first read, one byte, gives one size; every later read another.
        let _first = serve(
            &mut server,
            zip.clone(),
            Matcher::Exact("bytes=0-0".to_owned()),
            |len| len,
        )
        .create();
        let _later = serve(
            &mut server,
            zip,
            Matcher::Regex(r"^bytes=(0-[1-9]\d*|[1-9]\d*-\d+)$".to_owned()),
            |len| len + 1,
        )
        .create();
        let error = extract(&server, &scratch.target()).unwrap_err();
        assert_eq!(error, RemoteZipError::SourceChanged);
        assert!(!scratch.target().exists());
        assert!(!scratch.part().exists());
        for text in [error.to_string(), format!("{error:?}")] {
            for secret in ["s3cr3t", "127.0.0.1", "split.apk"] {
                assert!(!text.contains(secret), "{secret:?} leaked: {text}");
            }
        }
    }
}
