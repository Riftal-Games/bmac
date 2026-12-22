//! Checks a zip's central directory, the list of its entries, before the zip reader loads it.
//!
//! The reader keeps every entry in memory and has no limit on them. An archive inside another can be mostly entries
//! and still be small in the outer one, so the entries are counted here first, and none is kept.
//!
//! This check and the reader must look at the same directory. A file can hold several end records, and the reader
//! falls back to an earlier one when a later one does not work out. So [`check`] takes the last end record there is,
//! which the reader tries first, and refuses the file unless everything the reader asks of a record holds:
//!
//! - The directory ends where its end record starts, and holds exactly the entries the record states, one after the
//!   other. The reader never falls back from a record with such a directory.
//! - A zip64 record has no data after its fixed fields, and is right before its locator.
//!
//! The reader is then told where the archive starts ([`Directory::archive_start`]). Without that it searches the file
//! for signatures and keeps the place of each one it finds, which a file made of signatures turns into gigabytes.

#[cfg(test)]
mod tests;

use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};

use zip::result::ZipError;

use super::{ArchiveError, Limits, Used};

/// The largest central directory read, in bytes. It holds each entry's name, extra fields and comment, some 100 to
/// 200 bytes in all, so this is ample for as many entries as [`Limits`] allows by default.
const DIRECTORY_MAX: u64 = 32 * 1024 * 1024;

const ENTRY_SIGNATURE: [u8; 4] = *b"PK\x01\x02";
const END_SIGNATURE: [u8; 4] = *b"PK\x05\x06";
const ZIP64_END_SIGNATURE: [u8; 4] = *b"PK\x06\x06";
const ZIP64_LOCATOR_SIGNATURE: [u8; 4] = *b"PK\x06\x07";

/// The length of an entry in the directory, before its name, extra fields and comment.
const ENTRY_LEN: usize = 46;

/// The length of the end record, before the archive's comment.
const END_LEN: usize = 22;

const ZIP64_END_LEN: usize = 56;

const ZIP64_LOCATOR_LEN: usize = 20;

/// The size a zip64 end record of [`ZIP64_END_LEN`] states, which leaves out the signature and the size itself.
const ZIP64_END_STATED: u64 = 44;

/// Where a checked central directory is.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Directory {
    /// The offset in the file that the offsets in the archive count from: 0 unless something is in front of it.
    pub(super) archive_start: u64,
    /// The offset of the first entry in the file.
    pub(super) start: u64,
}

/// What an end record states.
struct End {
    entries: u64,
    size: u64,
    /// The offset of the directory in the archive.
    offset: u64,
    /// The offset of the record in the file.
    at: u64,
}

/// Finds the central directory of the zip in `reader` and checks it, with its number of entries held to what `used`
/// leaves of `limits`. Memory use does not depend on the file.
pub(super) fn check<R: Read + Seek>(
    reader: &mut BufReader<R>,
    limits: &Limits,
    used: &Used,
) -> Result<Directory, ArchiveError> {
    let end = find_end(reader)?;
    if end.entries > limits.max_entries.saturating_sub(used.entries) {
        return Err(ArchiveError::TooManyEntries {
            limit: limits.max_entries,
        });
    }
    if end.size > DIRECTORY_MAX {
        return Err(ArchiveError::DirectoryTooLarge {
            limit: DIRECTORY_MAX,
        });
    }
    let start = end
        .at
        .checked_sub(end.size)
        .ok_or_else(|| invalid("the central directory does not fit in front of its end"))?;
    let archive_start = start
        .checked_sub(end.offset)
        .ok_or_else(|| invalid("the central directory does not end at its end record"))?;

    seek(reader, start)?;
    let mut at = start;
    let mut entries = 0;
    while at < end.at && entries < end.entries {
        let entry: [u8; ENTRY_LEN] = read(reader)?;
        if !entry.starts_with(&ENTRY_SIGNATURE) {
            return Err(invalid("something else is in the central directory"));
        }
        let rest = [28, 30, 32].map(|field| u64::from(u16_at(&entry, field)));
        let rest: u64 = rest.iter().sum();
        skip(reader, rest)?;
        at += ENTRY_LEN as u64 + rest;
        entries += 1;
    }
    if at != end.at || entries != end.entries {
        return Err(invalid(
            "the central directory does not hold the entries its end record states",
        ));
    }
    Ok(Directory {
        archive_start,
        start,
    })
}

/// Reads the last end record in `reader`, or the zip64 one that takes its place.
fn find_end<R: Read + Seek>(reader: &mut BufReader<R>) -> Result<End, ArchiveError> {
    let len = reader.seek(SeekFrom::End(0)).map_err(read_error)?;
    let tail_start = len.saturating_sub(END_LEN as u64 + u64::from(u16::MAX));
    seek(reader, tail_start)?;
    let mut tail = Vec::new();
    reader
        .take(len - tail_start)
        .read_to_end(&mut tail)
        .map_err(read_error)?;
    let found = tail
        .windows(END_SIGNATURE.len())
        .rposition(|bytes| bytes == END_SIGNATURE)
        .ok_or_else(|| invalid("no end of central directory"))?;
    let (record, comment) = tail[found..]
        .split_first_chunk::<END_LEN>()
        .ok_or_else(|| invalid("the end of central directory is cut"))?;
    if comment.len() < usize::from(u16_at(record, 20)) {
        return Err(invalid("the archive comment is cut"));
    }
    let at = tail_start + found as u64;
    let end = End {
        entries: u16_at(record, 10).into(),
        size: u32_at(record, 12).into(),
        offset: u32_at(record, 16).into(),
        at,
    };

    let may_be_zip64 = u16_at(record, 10) == u16::MAX
        || u32_at(record, 12) == u32::MAX
        || u32_at(record, 16) == u32::MAX;
    if may_be_zip64 && let Some(locator_at) = at.checked_sub(ZIP64_LOCATOR_LEN as u64) {
        seek(reader, locator_at)?;
        let locator: [u8; ZIP64_LOCATOR_LEN] = read(reader)?;
        if locator.starts_with(&ZIP64_LOCATOR_SIGNATURE) {
            return zip64_end(reader, &locator, locator_at);
        }
    }
    let one_disk = u32_at(record, 4) == 0 && u16_at(record, 8) == u16_at(record, 10);
    one_disk.then_some(end).ok_or_else(more_disks)
}

/// Reads the zip64 end record right before its `locator`, which is at `locator_at`.
fn zip64_end<R: Read + Seek>(
    reader: &mut BufReader<R>,
    locator: &[u8; ZIP64_LOCATOR_LEN],
    locator_at: u64,
) -> Result<End, ArchiveError> {
    let at = locator_at
        .checked_sub(ZIP64_END_LEN as u64)
        .ok_or_else(|| invalid("no zip64 end of central directory"))?;
    seek(reader, at)?;
    let record: [u8; ZIP64_END_LEN] = read(reader)?;
    if !record.starts_with(&ZIP64_END_SIGNATURE) || u64_at(&record, 4) != ZIP64_END_STATED {
        return Err(invalid("no zip64 end of central directory at its locator"));
    }
    let end = End {
        entries: u64_at(&record, 32),
        size: u64_at(&record, 40),
        offset: u64_at(&record, 48),
        at,
    };
    let one_disk = u32_at(locator, 4) == 0
        && u32_at(locator, 16) <= 1
        && u64_at(&record, 16) == 0
        && u64_at(&record, 24) == end.entries;
    if !one_disk {
        return Err(more_disks());
    }
    // The reader looks for the record where the locator says it is, not in front of the locator.
    if end.offset.checked_add(end.size) != Some(u64_at(locator, 8)) {
        return Err(invalid("the zip64 locator gives another place"));
    }
    Ok(end)
}

fn seek(reader: &mut impl Seek, to: u64) -> Result<(), ArchiveError> {
    reader
        .seek(SeekFrom::Start(to))
        .map(drop)
        .map_err(read_error)
}

/// Moves on `count` bytes, which are read only if they are in the buffer already.
fn skip<R: Read + Seek>(reader: &mut BufReader<R>, count: u64) -> Result<(), ArchiveError> {
    // At most three `u16` lengths, so it fits.
    reader.seek_relative(count as i64).map_err(read_error)
}

fn read<const N: usize>(reader: &mut impl BufRead) -> Result<[u8; N], ArchiveError> {
    let mut bytes = [0; N];
    reader
        .read_exact(&mut bytes)
        .map_err(|error| match error.kind() {
            io::ErrorKind::UnexpectedEof => invalid("the archive is cut"),
            _ => read_error(error),
        })?;
    Ok(bytes)
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(array_at(bytes, at))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(array_at(bytes, at))
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(array_at(bytes, at))
}

fn array_at<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    std::array::from_fn(|n| bytes[at + n])
}

fn read_error(error: io::Error) -> ArchiveError {
    ArchiveError::Zip(ZipError::Io(error))
}

pub(super) fn invalid(reason: &'static str) -> ArchiveError {
    ArchiveError::Zip(ZipError::InvalidArchive(reason.into()))
}

fn more_disks() -> ArchiveError {
    invalid("the archive is one part of several")
}
