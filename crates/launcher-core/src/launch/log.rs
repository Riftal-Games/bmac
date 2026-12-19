//! A game's log: the file its output is opened onto, and the follow that hands each line on as it arrives.
//!
//! The client's stdout and stderr are the same open file, never a pipe. A game outlives a bmac that exits without
//! stopping it, and nothing is left to read a pipe then: the client's next write would end it with SIGPIPE.

#[cfg(test)]
mod tests;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{LaunchError, write_error};

/// How many logs a profile keeps, the newest included.
pub const KEEP_LOGS: usize = 10;

/// How often a follow looks for more of the file.
pub const FOLLOW_POLL: Duration = Duration::from_millis(100);

const EXTENSION: &str = ".log";

/// `20261219T153012Z`: sorts by time as text, and has no `:`, which Finder shows as `/`.
const STAMP_LEN: usize = 16;

/// Launches within one second get `_02`, `_03` and so on up to `_99` after the stamp. `_` sorts after the `.` of
/// the first one's extension, and two digits keep `_10` after `_09`, so the names still sort by time.
const MAX_SAME_SECOND: u32 = 99;

/// The longest line a follow hands on. Longer output without a newline is handed on in pieces of this size, so a
/// client that never writes a newline cannot grow the follow's memory without bound.
pub const MAX_LINE: usize = 64 * 1024;

/// One launch's log file, open for the client to write.
#[derive(Debug)]
pub struct GameLog {
    path: PathBuf,
    file: File,
}

impl GameLog {
    /// Creates `<logs>/<profile>/<UTC stamp of now>.log`, readable by the user only, then deletes all but the
    /// newest [`KEEP_LOGS`] logs in that folder, never the one it created. Refuses a `logs` or profile folder that
    /// is a symbolic link: bmac writes and deletes logs only in its own folders.
    pub(crate) fn create(logs: &Path, profile: &str, now: SystemTime) -> Result<Self, LaunchError> {
        let dir = logs.join(profile);
        for folder in [logs, dir.as_path()] {
            real_folder(folder)?;
        }
        Self::create_in(&dir, now).map_err(|source| write_error(&dir, source))
    }

    fn create_in(dir: &Path, now: SystemTime) -> io::Result<Self> {
        let stamp = utc_stamp(now);
        let mut options = OpenOptions::new();
        options.append(true).create_new(true).mode(0o600);
        let mut attempt = next_in_second(dir, &stamp)?;
        let (path, file) = loop {
            if attempt > MAX_SAME_SECOND {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            let name = match attempt {
                1 => format!("{stamp}{EXTENSION}"),
                n => format!("{stamp}_{n:02}{EXTENSION}"),
            };
            let path = dir.join(name);
            match options.open(&path) {
                Ok(file) => break (path, file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
                Err(error) => return Err(error),
            }
        };
        prune(dir, KEEP_LOGS, &path)?;
        Ok(Self { path, file })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Opens the log for reading from its start, for [`follow`].
    pub fn reader(&self) -> io::Result<File> {
        File::open(&self.path)
    }

    /// Opens `command`'s stdout and stderr onto the log. Both share one append-mode file, so their lines
    /// interleave in the order they were written.
    pub(crate) fn attach(&self, command: &mut Command) -> io::Result<()> {
        command
            .stdout(Stdio::from(self.file.try_clone()?))
            .stderr(Stdio::from(self.file.try_clone()?));
        Ok(())
    }
}

/// The number the next log with `stamp` gets: one past the highest already in `dir`, the plain name counting as 1.
/// Not the first free one: once the plain name is pruned, it would sort before the others of that second.
fn next_in_second(dir: &Path, stamp: &str) -> io::Result<u32> {
    let mut highest = 0;
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        let Some(name) = name.to_str().filter(|name| is_log_name(name)) else {
            continue;
        };
        let Some(rest) = name.strip_prefix(stamp) else {
            continue;
        };
        let number = match rest
            .strip_suffix(EXTENSION)
            .and_then(|n| n.strip_prefix('_'))
        {
            Some(digits) => digits.parse().unwrap_or(0),
            None => 1,
        };
        highest = highest.max(number);
    }
    Ok(highest + 1)
}

/// Creates `folder` if it is missing, and refuses it if it is a symbolic link or not a folder.
fn real_folder(folder: &Path) -> Result<(), LaunchError> {
    match fs::symlink_metadata(folder) {
        Ok(meta) if meta.is_symlink() => Err(LaunchError::LinkedLogFolder(folder.to_path_buf())),
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(write_error(
            folder,
            io::Error::from(io::ErrorKind::NotADirectory),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(folder).map_err(|source| write_error(folder, source))
        }
        Err(source) => Err(write_error(folder, source)),
    }
}

/// Deletes all but the newest `keep` logs in `dir`, `current` always among those kept, whatever its stamp says
/// beside the others'. Other files, and links named like logs, are left alone.
fn prune(dir: &Path, keep: usize, current: &Path) -> io::Result<()> {
    let current = current.file_name();
    let mut logs = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if let Some(name) = entry.file_name().to_str()
            && is_log_name(name)
            && Some(entry.file_name().as_os_str()) != current
            && entry.file_type()?.is_file()
        {
            logs.push(name.to_owned());
        }
    }
    logs.sort_unstable_by(|a, b| b.cmp(a));
    for name in logs.iter().skip(keep.saturating_sub(1)) {
        // An old log that cannot be deleted is no reason to refuse the launch; the next launch tries again.
        let _ = fs::remove_file(dir.join(name));
    }
    Ok(())
}

/// `<stamp>.log` or `<stamp>_<nn>.log`, as [`GameLog::create`] names them.
fn is_log_name(name: &str) -> bool {
    let Some(rest) = name.strip_suffix(EXTENSION) else {
        return false;
    };
    let (stamp, suffix) = rest.split_at_checked(STAMP_LEN).unwrap_or((rest, "x"));
    let stamp_ok = stamp.bytes().enumerate().all(|(i, b)| match i {
        8 => b == b'T',
        15 => b == b'Z',
        _ => b.is_ascii_digit(),
    });
    let suffix_ok = suffix.is_empty()
        || suffix
            .strip_prefix('_')
            .is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()));
    stamp_ok && suffix_ok
}

/// `YYYYMMDDTHHMMSSZ` in UTC. A time before 1970 reads as 1970.
fn utc_stamp(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX / 2);
    let of_day = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// The proleptic Gregorian date `days` after 1970-01-01, by Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

/// Reads `log` as it grows and hands each line to `on_line`, without its `\n` or a `\r` before it, until
/// `exited` reads true and the log is read to its end. A partial line waits for its newline; the last one is
/// handed on at the end even without one. Output longer than [`MAX_LINE`] without a newline is handed on in
/// pieces of that size. Bytes that are not UTF-8 read as U+FFFD, as does a character split between two pieces.
pub fn follow(
    mut log: impl Read,
    exited: &AtomicBool,
    mut on_line: impl FnMut(&str),
) -> io::Result<()> {
    let mut pending = Pending::default();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        // The flag is read before the file: whatever the client wrote before it exited is in the file once the
        // flag is set, so the reads after a true flag reach the real end.
        let finished = exited.load(Ordering::SeqCst);
        loop {
            match log.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    pending.bytes.extend_from_slice(&chunk[..read]);
                    pending.hand_on_lines(&mut on_line);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        if finished {
            if !pending.bytes.is_empty() {
                on_line(&line_text(&pending.bytes));
            }
            return Ok(());
        }
        thread::sleep(FOLLOW_POLL);
    }
}

/// What a follow has read but not handed on: a line with no newline yet, at most [`MAX_LINE`] bytes once
/// [`Pending::hand_on_lines`] returns.
#[derive(Default)]
struct Pending {
    bytes: Vec<u8>,
    /// How far `bytes` is known to hold no newline, so each byte is looked at once.
    scanned: usize,
}

impl Pending {
    /// Hands on every complete line, and every [`MAX_LINE`] bytes that have no newline, and keeps the rest.
    fn hand_on_lines(&mut self, on_line: &mut impl FnMut(&str)) {
        let mut start = 0;
        loop {
            // One byte past the cap, so a newline right after a line of exactly MAX_LINE bytes ends that line.
            let limit = (start + MAX_LINE + 1).min(self.bytes.len());
            let newline = self.bytes[self.scanned..limit]
                .iter()
                .position(|&b| b == b'\n');
            if let Some(offset) = newline {
                let end = self.scanned + offset;
                on_line(&line_text(&self.bytes[start..end]));
                start = end + 1;
            } else if limit - start > MAX_LINE {
                on_line(&line_text(&self.bytes[start..start + MAX_LINE]));
                start += MAX_LINE;
            } else {
                self.scanned = limit;
                break;
            }
            self.scanned = start;
        }
        self.bytes.drain(..start);
        self.scanned -= start;
    }
}

fn line_text(line: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(line))
}
