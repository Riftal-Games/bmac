//! Writes one entry of a remote zip to disk while transferring little more than that entry. Ranged reads fetch
//! the end of central directory record, the central directory, the entry's local header and its data, nothing
//! else.
//!
//! The zip is untrusted input, as APKs are in [`super::extract`]. Every size and offset taken from it is checked
//! against the file and against fixed limits before anything is read or allocated, and errors hold no name or
//! text from the archive. Zip64, multi-disk and encrypted zips are refused; an APK split is none of these.
//!
//! The entry goes to `<target>.part`, which is renamed to `target` only once it holds exactly the entry's
//! uncompressed size and its CRC-32 matches. Any error or a cancel removes the `.part`. Checking the result's hash
//! is the caller's job.

use std::borrow::Cow;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use flate2::{Crc, Decompress, FlushDecompress, Status};

use crate::download::{self, DownloadError, RangeRead, Remote};
use crate::http::Http;

/// The largest central directory read. 4 MiB holds tens of thousands of entries, far more than an APK split has.
pub const MAX_CENTRAL_DIRECTORY: u64 = 4 << 20;

const END_RECORD: usize = 22;
const MAX_COMMENT: usize = u16::MAX as usize;
const LOCAL_HEADER: usize = 30;
const CENTRAL_HEADER: usize = 46;
const ZIP64_LOCATOR: usize = 20;

/// The most bytes of entry data asked for in one read, which also bounds the memory a read takes and how often
/// progress and cancel are checked.
const CHUNK: u64 = 1 << 20;
const INFLATE_BUFFER: usize = 64 * 1024;

const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const END_SIGNATURE: u32 = 0x0605_4b50;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;

const FLAG_ENCRYPTED: u16 = 1;
const FLAG_DATA_DESCRIPTOR: u16 = 1 << 3;
const FLAG_STRONG_ENCRYPTION: u16 = 1 << 6;

const STORED: u16 = 0;
const DEFLATED: u16 = 8;

/// A file that can be read by byte ranges.
pub trait RangeSource {
    /// The file's size in bytes.
    fn size(&mut self, cancel: &AtomicBool) -> Result<u64, RemoteZipError>;

    /// Bytes `[start, start + len)`, exactly `len` of them. `len` is never 0.
    fn read(
        &mut self,
        start: u64,
        len: u64,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, RemoteZipError>;
}

/// A remote file read with [`download::read_range`], under its redirect, header, host and https rules. Every
/// answer's total size must be the first one's, so a file that changes between reads is refused.
pub struct HttpSource<'a> {
    http: &'a Http,
    remote: &'a Remote<'a>,
    total: Option<u64>,
}

impl<'a> HttpSource<'a> {
    pub fn new(http: &'a Http, remote: &'a Remote<'a>) -> Self {
        Self {
            http,
            remote,
            total: None,
        }
    }

    fn range(
        &mut self,
        start: u64,
        len: u64,
        cancel: &AtomicBool,
    ) -> Result<RangeRead, RemoteZipError> {
        let read =
            download::read_range(self.http, self.remote, start, len, cancel).map_err(|error| {
                match error {
                    DownloadError::Cancelled => RemoteZipError::Cancelled,
                    error => RemoteZipError::Read(error),
                }
            })?;
        match self.total {
            Some(total) if total != read.total => return Err(RemoteZipError::SourceChanged),
            _ => self.total = Some(read.total),
        }
        Ok(read)
    }
}

impl RangeSource for HttpSource<'_> {
    fn size(&mut self, cancel: &AtomicBool) -> Result<u64, RemoteZipError> {
        if let Some(total) = self.total {
            return Ok(total);
        }
        // Only a ranged answer carries the size; one byte is the least that can be asked for.
        Ok(self.range(0, 1, cancel)?.total)
    }

    fn read(
        &mut self,
        start: u64,
        len: u64,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, RemoteZipError> {
        Ok(self.range(start, len, cancel)?.bytes)
    }
}

/// Writes the entry `name` of the zip `source` reads to `target`, and returns its size. Refuses an entry whose
/// uncompressed size is over `max_size` before reading its data. `progress` gets the uncompressed bytes written so
/// far, never decreasing, the last value equal to the entry's size. Setting `cancel` stops the work with
/// [`RemoteZipError::Cancelled`].
pub fn extract_entry(
    source: &mut dyn RangeSource,
    name: &str,
    max_size: u64,
    target: &Path,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<u64, RemoteZipError> {
    let mut part = Part::new(target);
    check(cancel)?;
    let entry = locate(source, name.as_bytes(), max_size, cancel)?;
    let dir = target
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(disk)?;
    let file = File::create(&part.path).map_err(disk)?;
    let mut sink = Sink {
        file: BufWriter::new(file),
        written: 0,
        size: entry.uncompressed,
        crc: Crc::new(),
        progress,
    };
    copy_data(source, &entry, &mut sink, cancel)?;
    sink.finish(entry.crc)?;
    fs::rename(&part.path, target).map_err(disk)?;
    part.keep = true;
    Ok(entry.uncompressed)
}

/// Where an entry's data lies and what it must turn into.
struct Located {
    method: u16,
    crc: u32,
    compressed: u64,
    uncompressed: u64,
    /// Offset of the first data byte in the file.
    data: u64,
}

fn locate(
    source: &mut dyn RangeSource,
    name: &[u8],
    max_size: u64,
    cancel: &AtomicBool,
) -> Result<Located, RemoteZipError> {
    let size = source.size(cancel)?;
    if size < END_RECORD as u64 {
        return Err(RemoteZipError::NotAZip);
    }
    let tail_len = size.min((END_RECORD + MAX_COMMENT) as u64);
    let tail_start = size - tail_len;
    let tail = fetch(source, tail_start, tail_len, cancel)?;
    let end_at = find_end(&tail).ok_or(RemoteZipError::NotAZip)?;
    let end = &tail[end_at..end_at + END_RECORD];
    let end_offset = tail_start + end_at as u64;
    if end_at >= ZIP64_LOCATOR && u32_at(&tail, end_at - ZIP64_LOCATOR) == ZIP64_LOCATOR_SIGNATURE {
        return Err(RemoteZipError::Zip64);
    }
    let this_disk = u16_at(end, 4);
    let directory_disk = u16_at(end, 6);
    let disk_entries = u16_at(end, 8);
    let entries = u16_at(end, 10);
    let directory_size = u32_at(end, 12);
    let directory_offset = u32_at(end, 16);
    if entries == u16::MAX
        || disk_entries == u16::MAX
        || directory_size == u32::MAX
        || directory_offset == u32::MAX
    {
        return Err(RemoteZipError::Zip64);
    }
    if this_disk != 0 || directory_disk != 0 || disk_entries != entries {
        return Err(RemoteZipError::Damaged);
    }
    let directory_size = u64::from(directory_size);
    let directory_offset = u64::from(directory_offset);
    if directory_size > MAX_CENTRAL_DIRECTORY {
        return Err(RemoteZipError::CentralDirectoryTooLarge {
            size: directory_size,
            limit: MAX_CENTRAL_DIRECTORY,
        });
    }
    let directory_end = directory_offset + directory_size;
    if directory_end > end_offset {
        return Err(RemoteZipError::Damaged);
    }
    // The directory sits right before the end record, so in most zips the tail already holds it.
    let directory = if directory_offset >= tail_start {
        let from = (directory_offset - tail_start) as usize;
        let to = (directory_end - tail_start) as usize;
        Cow::Borrowed(&tail[from..to])
    } else {
        Cow::Owned(fetch(source, directory_offset, directory_size, cancel)?)
    };
    let central = find_central(&directory, entries, name)?;

    let flags = u16_at(central, 8);
    let method = u16_at(central, 10);
    let crc = u32_at(central, 16);
    let compressed = u32_at(central, 20);
    let uncompressed = u32_at(central, 24);
    let start_disk = u16_at(central, 34);
    let local = u32_at(central, 42);
    if compressed == u32::MAX
        || uncompressed == u32::MAX
        || local == u32::MAX
        || start_disk == u16::MAX
    {
        return Err(RemoteZipError::Zip64);
    }
    if flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENCRYPTION) != 0 {
        return Err(RemoteZipError::Encrypted);
    }
    if method != STORED && method != DEFLATED {
        return Err(RemoteZipError::Compression);
    }
    let compressed = u64::from(compressed);
    let uncompressed = u64::from(uncompressed);
    if uncompressed > max_size {
        return Err(RemoteZipError::TooLarge {
            size: uncompressed,
            limit: max_size,
        });
    }
    let sizes_fit = match method {
        STORED => compressed == uncompressed,
        _ => compressed <= deflate_bound(uncompressed),
    };
    if !sizes_fit || start_disk != 0 {
        return Err(RemoteZipError::Damaged);
    }

    let local = u64::from(local);
    let header_len = (LOCAL_HEADER + name.len()) as u64;
    if local + header_len > directory_offset {
        return Err(RemoteZipError::Damaged);
    }
    let header = fetch(source, local, header_len, cancel)?;
    if u32_at(&header, 0) != LOCAL_SIGNATURE {
        return Err(RemoteZipError::Damaged);
    }
    if usize::from(u16_at(&header, 26)) != name.len() || &header[LOCAL_HEADER..] != name {
        return Err(RemoteZipError::NameMismatch);
    }
    let local_flags = u16_at(&header, 6);
    if local_flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENCRYPTION) != 0 {
        return Err(RemoteZipError::Encrypted);
    }
    // With a data descriptor the local header may leave CRC and sizes zero; the central directory has them.
    let local_matches = u16_at(&header, 8) == method
        && (local_flags & FLAG_DATA_DESCRIPTOR != 0
            || (u32_at(&header, 14) == crc
                && u64::from(u32_at(&header, 18)) == compressed
                && u64::from(u32_at(&header, 22)) == uncompressed));
    if !local_matches {
        return Err(RemoteZipError::Damaged);
    }
    let data = local + header_len + u64::from(u16_at(&header, 28));
    if data + compressed > directory_offset {
        return Err(RemoteZipError::Damaged);
    }
    Ok(Located {
        method,
        crc,
        compressed,
        uncompressed,
        data,
    })
}

/// The position of the end of central directory record in `tail`, the file's last bytes: the last signature whose
/// comment length reaches exactly to the end of the file.
fn find_end(tail: &[u8]) -> Option<usize> {
    (0..=tail.len().checked_sub(END_RECORD)?).rev().find(|&at| {
        u32_at(tail, at) == END_SIGNATURE
            && at + END_RECORD + usize::from(u16_at(tail, at + 20)) == tail.len()
    })
}

/// The central header, name included, of the one entry called `name`. Walks `entries` headers, each checked to lie
/// inside `directory`, which they must fill exactly: bytes the walk leaves over are a directory that other readers
/// may read differently.
fn find_central<'a>(
    directory: &'a [u8],
    entries: u16,
    name: &[u8],
) -> Result<&'a [u8], RemoteZipError> {
    let mut at = 0;
    let mut found = None;
    for _ in 0..entries {
        let fixed = directory
            .get(at..at + CENTRAL_HEADER)
            .ok_or(RemoteZipError::Damaged)?;
        if u32_at(fixed, 0) != CENTRAL_SIGNATURE {
            return Err(RemoteZipError::Damaged);
        }
        let name_len = usize::from(u16_at(fixed, 28));
        let rest = name_len + usize::from(u16_at(fixed, 30)) + usize::from(u16_at(fixed, 32));
        let header = directory
            .get(at..at + CENTRAL_HEADER + name_len)
            .ok_or(RemoteZipError::Damaged)?;
        if at + CENTRAL_HEADER + rest > directory.len() {
            return Err(RemoteZipError::Damaged);
        }
        if &header[CENTRAL_HEADER..] == name {
            // Two entries of one name mean different things to different readers.
            if found.is_some() {
                return Err(RemoteZipError::DuplicateEntry);
            }
            found = Some(header);
        }
        at += CENTRAL_HEADER + rest;
    }
    if at != directory.len() {
        return Err(RemoteZipError::Damaged);
    }
    found.ok_or(RemoteZipError::NoEntry)
}

/// The most compressed bytes a deflated entry of `size` bytes may declare. Deflate's stored blocks add 5 bytes
/// per block of up to 64 KiB; this leaves room for writers that use smaller blocks and still stops a directory
/// from naming far more data than the entry can need.
fn deflate_bound(size: u64) -> u64 {
    size + size / 1024 + 1024
}

fn copy_data(
    source: &mut dyn RangeSource,
    entry: &Located,
    sink: &mut Sink,
    cancel: &AtomicBool,
) -> Result<(), RemoteZipError> {
    let mut inflater = (entry.method == DEFLATED).then(Inflater::new);
    sink.report();
    let end = entry.data + entry.compressed;
    let mut at = entry.data;
    while at < end {
        let len = (end - at).min(CHUNK);
        let chunk = fetch(source, at, len, cancel)?;
        at += len;
        match &mut inflater {
            None => sink.write(&chunk)?,
            Some(inflater) => inflater.feed(&chunk, sink, FlushDecompress::None)?,
        }
        sink.report();
    }
    if let Some(mut inflater) = inflater {
        if !inflater.ended {
            inflater.feed(&[], sink, FlushDecompress::Finish)?;
        }
        if !inflater.ended {
            return Err(RemoteZipError::Damaged);
        }
        sink.report();
    }
    Ok(())
}

struct Inflater {
    decompress: Decompress,
    buffer: Vec<u8>,
    ended: bool,
}

impl Inflater {
    fn new() -> Self {
        Self {
            decompress: Decompress::new(false),
            buffer: vec![0; INFLATE_BUFFER],
            ended: false,
        }
    }

    /// Inflates all of `input` into `sink`. Bytes after the end of the deflate stream are refused.
    fn feed(
        &mut self,
        mut input: &[u8],
        sink: &mut Sink,
        flush: FlushDecompress,
    ) -> Result<(), RemoteZipError> {
        loop {
            if self.ended {
                return if input.is_empty() {
                    Ok(())
                } else {
                    Err(RemoteZipError::Damaged)
                };
            }
            let read_before = self.decompress.total_in();
            let written_before = self.decompress.total_out();
            let status = self
                .decompress
                .decompress(input, &mut self.buffer, flush)
                .map_err(|_| RemoteZipError::Damaged)?;
            let consumed = (self.decompress.total_in() - read_before) as usize;
            let produced = (self.decompress.total_out() - written_before) as usize;
            input = &input[consumed..];
            sink.write(&self.buffer[..produced])?;
            if status == Status::StreamEnd {
                self.ended = true;
            } else if consumed == 0 && produced == 0 {
                return if input.is_empty() {
                    Ok(())
                } else {
                    Err(RemoteZipError::Damaged)
                };
            }
        }
    }
}

/// The `.part` file and what has gone into it.
struct Sink<'a> {
    file: BufWriter<File>,
    written: u64,
    size: u64,
    crc: Crc,
    progress: &'a mut dyn FnMut(u64),
}

impl Sink<'_> {
    /// Refuses a byte past the entry's declared size before writing it, so a deflate bomb costs at most one
    /// inflate buffer.
    fn write(&mut self, bytes: &[u8]) -> Result<(), RemoteZipError> {
        let written = self.written + bytes.len() as u64;
        if written > self.size {
            return Err(RemoteZipError::SizeMismatch);
        }
        self.file.write_all(bytes).map_err(disk)?;
        self.crc.update(bytes);
        self.written = written;
        Ok(())
    }

    fn report(&mut self) {
        (self.progress)(self.written);
    }

    fn finish(mut self, crc: u32) -> Result<(), RemoteZipError> {
        if self.written != self.size {
            return Err(RemoteZipError::SizeMismatch);
        }
        if self.crc.sum() != crc {
            return Err(RemoteZipError::CrcMismatch);
        }
        self.file.flush().map_err(disk)
    }
}

/// `<target>.part`, removed when dropped unless kept.
struct Part {
    path: PathBuf,
    keep: bool,
}

impl Part {
    fn new(target: &Path) -> Self {
        let mut path = PathBuf::from(target);
        path.as_mut_os_string().push(".part");
        Self { path, keep: false }
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.keep {
            // Best effort: the error being returned matters more than a failed cleanup.
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn fetch(
    source: &mut dyn RangeSource,
    start: u64,
    len: u64,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, RemoteZipError> {
    check(cancel)?;
    if len == 0 {
        return Ok(Vec::new());
    }
    let bytes = source.read(start, len, cancel)?;
    if bytes.len() as u64 != len {
        return Err(RemoteZipError::Read(DownloadError::BadRange));
    }
    Ok(bytes)
}

fn check(cancel: &AtomicBool) -> Result<(), RemoteZipError> {
    if cancel.load(Ordering::Relaxed) {
        Err(RemoteZipError::Cancelled)
    } else {
        Ok(())
    }
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn disk(error: io::Error) -> RemoteZipError {
    RemoteZipError::Disk(error.kind())
}

/// Why an entry was not extracted. Holds no name or text from the zip, and no URL, header or body text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RemoteZipError {
    /// Reading a range of the file failed.
    Read(DownloadError),
    /// The file's size changed between two reads.
    SourceChanged,
    /// No end of central directory record at the end of the file.
    NotAZip,
    Zip64,
    CentralDirectoryTooLarge {
        size: u64,
        limit: u64,
    },
    /// A signature, offset or size that does not fit the file, a multi-disk zip, or entry data that does not
    /// inflate.
    Damaged,
    NoEntry,
    /// More than one entry has the name asked for.
    DuplicateEntry,
    Encrypted,
    /// Neither stored nor deflated.
    Compression,
    TooLarge {
        size: u64,
        limit: u64,
    },
    /// The entry's local header names another entry than its central header does.
    NameMismatch,
    /// The entry holds more or fewer bytes than its headers declare.
    SizeMismatch,
    CrcMismatch,
    /// Writing the `.part` file, or renaming it, failed.
    Disk(io::ErrorKind),
    Cancelled,
}

impl fmt::Display for RemoteZipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(error) => write!(f, "could not read the remote zip: {error}"),
            Self::SourceChanged => f.write_str("the remote zip changed while it was being read"),
            Self::NotAZip => f.write_str("the remote file is not a zip"),
            Self::Zip64 => f.write_str("the remote zip uses zip64, which bmac does not read"),
            Self::CentralDirectoryTooLarge { size, limit } => write!(
                f,
                "the remote zip's directory is {size} bytes, more than the {limit} bytes allowed"
            ),
            Self::Damaged => f.write_str("the remote zip is damaged or inconsistent"),
            Self::NoEntry => f.write_str("the remote zip has no entry of that name"),
            Self::DuplicateEntry => {
                f.write_str("the remote zip has more than one entry of that name")
            }
            Self::Encrypted => f.write_str("the entry is encrypted"),
            Self::Compression => {
                f.write_str("the entry uses a compression method other than deflate")
            }
            Self::TooLarge { size, limit } => {
                write!(
                    f,
                    "the entry is {size} bytes, more than the {limit} bytes allowed"
                )
            }
            Self::NameMismatch => f.write_str("the entry's local header names a different entry"),
            Self::SizeMismatch => {
                f.write_str("the entry does not hold the number of bytes its header declares")
            }
            Self::CrcMismatch => f.write_str("the entry's checksum does not match its data"),
            Self::Disk(kind) => write!(f, "could not write the entry: {kind}"),
            Self::Cancelled => f.write_str("reading the remote zip was cancelled"),
        }
    }
}

impl std::error::Error for RemoteZipError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
