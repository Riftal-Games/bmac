//! The one game bmac runs at a time, as every bmac process sees it.
//!
//! Every client run shares `XDG_DATA_HOME`, and so the `file_handler` socket, so bmac runs one game at a time.
//! `<data dir>/game-running.json` records it: the game's pid and start time, the profile, the log, and the bmac
//! process that started it (the owner). [`claim`] refuses while a live record exists; [`Claim::start`] starts the
//! game and writes the record; [`Playing`] removes it once the game has ended.
//!
//! A record is live only while its pid still has the start time read when the game started, and `ps -o comm`
//! shows the helper bundle's executable for it. `comm` is the process's argv[0], not the path the kernel ran: a
//! launch starts the game with argv[0] set to that executable's path, and the live run of T-058 showed it for the
//! real game. Anything else, a pid that is gone, reused by another program, or left a zombie, makes the record
//! stale, and it is removed. Nothing is ever signalled on a stale record's behalf.
//!
//! [`stop_running`] stops the running game from any bmac process. It asks the owner, through
//! `<data dir>/game-stop.json`, to stop the game through [`Game::stop`], so the owner reports it as stopped. When the
//! owner is gone, or does not answer, it sends the same SIGTERM, then SIGKILL after the grace period, to the game's
//! process group itself, checking the record is still live before each signal.
//!
//! The record and the request are written to a temp file that is renamed into place, so a reader sees all of one or
//! none. Every change to the record happens under an exclusive `flock` on `<data dir>/.game-running.lock`, which
//! the system releases when its holder exits. A data folder, record or lock that is a symbolic link is refused.

#[cfg(test)]
mod tests;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rustix::fs::{FlockOperation, Mode, OFlags, flock};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process_group};
use serde::{Deserialize, Serialize};

use super::{Crash, Game, GameLog, Launch, LaunchError, Outcome, STOP_GRACE, write_error};
use crate::gamebundle;

/// The running game's record, in the data folder.
pub const RUNNING_FILE: &str = "game-running.json";

/// A stop asked of the process that started the game, in the data folder.
pub const STOP_FILE: &str = "game-stop.json";

/// Held while the record changes, in the data folder.
const LOCK_FILE: &str = ".game-running.lock";

const SCHEMA: u32 = 1;

/// How long a stop waits, past the grace period, for the game to end: for the owner to answer before the stop
/// signals the game itself, and for a killed game to be gone.
pub const STOP_SLACK: Duration = Duration::from_secs(5);

/// How often the owner looks for a stop request, and a stop looks at the game. Each look at the game runs `ps`.
const OWNER_POLL: Duration = Duration::from_millis(20);
const STOPPER_POLL: Duration = Duration::from_millis(50);

/// `ps` prints a process's start time in the local time zone and locale; these make it the same text for every
/// bmac process, whatever their environment.
const PS: &str = "/bin/ps";
const PS_ENV: [(&str, &str); 2] = [("LC_ALL", "C"), ("TZ", "UTC0")];

/// How often one check asks `ps` while a SIGINT keeps ending it. A Ctrl+C ends at most one `ps`, so running out takes
/// this many of them, each landing as a `ps` starts.
const PS_TRIES: usize = 5;

/// The tokens of `ps -o lstart`, as in `Sat Dec 19 10:49:42 2026`.
const LSTART_TOKENS: usize = 5;

/// The running game, as its record gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunningGame {
    schema: u32,
    pid: u32,
    started: String,
    profile: String,
    log: PathBuf,
    owner: u32,
    owner_started: String,
}

impl RunningGame {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// The id of the profile whose game this is.
    pub fn profile(&self) -> &str {
        &self.profile
    }

    pub fn log(&self) -> &Path {
        &self.log
    }
}

/// Which game a stop request is for.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopRequest {
    pid: u32,
    started: String,
}

/// The running game, if a live record names one. A stale record is removed.
pub fn running(data_dir: &Path) -> Result<Option<RunningGame>, LaunchError> {
    match read_record(data_dir)? {
        None => return Ok(None),
        Some(record) if is_live(data_dir, &record)? => return Ok(Some(record)),
        Some(_) => {}
    }
    let _lock = Lock::take(data_dir)?;
    live_or_cleared(data_dir)
}

/// [`running`], leaving a stale record in place, so that it never waits for the lock a [`Claim`] holds. For a caller
/// that itself holds a lock the claim's holder can wait for.
pub(crate) fn running_now(data_dir: &Path) -> Result<Option<RunningGame>, LaunchError> {
    match read_record(data_dir)? {
        Some(record) if is_live(data_dir, &record)? => Ok(Some(record)),
        _ => Ok(None),
    }
}

/// The right to start the one game: no live record existed when it was taken, and none can be written until it
/// is dropped or [`Claim::start`] has written its own. It holds the record's lock, so [`running`],
/// [`stop_running`], [`claim`] or a [`Playing`] wait on the same data folder blocks until then, on the thread that
/// holds it too.
pub struct Claim {
    data_dir: PathBuf,
    _lock: Lock,
}

/// Takes the [`Claim`], refusing with [`LaunchError::Playing`] while a game runs. Take it before
/// [`prepare`](super::prepare), which rebuilds the run folder a running game may be using.
pub fn claim(data_dir: &Path) -> Result<Claim, LaunchError> {
    claim_waiting(data_dir, || {})
}

/// [`claim`], calling `waiting` once first if another process holds the lock and the claim has to wait for it.
pub fn claim_waiting(data_dir: &Path, waiting: impl FnOnce()) -> Result<Claim, LaunchError> {
    let lock = Lock::take_waiting(data_dir, waiting)?;
    if let Some(game) = live_or_cleared(data_dir)? {
        return Err(LaunchError::Playing {
            profile: game.profile,
        });
    }
    Ok(Claim {
        data_dir: data_dir.to_path_buf(),
        _lock: lock,
    })
}

impl Claim {
    /// Starts `launch`'s game with its output on `log`, and writes the record in `launch`'s data folder, which must
    /// be the one the claim was taken on.
    pub fn start(self, launch: &Launch, log: &GameLog) -> Result<Playing, LaunchError> {
        debug_assert_eq!(self.data_dir, launch.data_dir);
        let command = launch.command(log).map_err(LaunchError::Start)?;
        self.start_command(
            &launch.data_dir,
            command,
            launch.profile.id(),
            log.path(),
            STOP_GRACE,
        )
    }

    /// Starts `command` as [`Game::start`] does and records it as `profile`'s game. A record that cannot be
    /// written stops the game again.
    pub(super) fn start_command(
        self,
        data_dir: &Path,
        command: Command,
        profile: &str,
        log: &Path,
        grace: Duration,
    ) -> Result<Playing, LaunchError> {
        let game = Game::start(command, grace).map_err(LaunchError::Start)?;
        let recorded = record_for(&game, profile, log).and_then(|record| {
            let _ = fs::remove_file(data_dir.join(STOP_FILE));
            write_atomic(data_dir, RUNNING_FILE, &record).map(|()| record)
        });
        match recorded {
            Ok(record) => Ok(Playing {
                game,
                record,
                data_dir: data_dir.to_path_buf(),
            }),
            Err(error) => {
                let _ = game.stop();
                Err(error)
            }
        }
    }
}

fn record_for(game: &Game, profile: &str, log: &Path) -> Result<RunningGame, LaunchError> {
    let started = |pid| {
        probe(pid)
            .map(|found| found.map(|process| process.started).unwrap_or_default())
            .map_err(LaunchError::ProcessCheck)
    };
    let owner = std::process::id();
    Ok(RunningGame {
        schema: SCHEMA,
        pid: game.pid(),
        started: started(game.pid())?,
        profile: profile.to_owned(),
        log: log.to_path_buf(),
        owner,
        owner_started: started(owner)?,
    })
}

/// A game this process started and recorded. Its waits also stop the game when another bmac process asks
/// ([`stop_running`]), and remove the record once the game has ended. Dropping it leaves the game running and its
/// record in place.
pub struct Playing {
    game: Game,
    record: RunningGame,
    data_dir: PathBuf,
}

impl Playing {
    pub fn pid(&self) -> u32 {
        self.game.pid()
    }

    /// [`Game::wait`], which also stops the game when another bmac process asks.
    pub fn wait(&self, stop: &AtomicBool) -> io::Result<Outcome> {
        self.watching(stop, |stop| self.game.wait(stop))
    }

    /// [`Game::wait_following`], which also stops the game when another bmac process asks.
    pub fn wait_following(
        &self,
        stop: &AtomicBool,
        log: impl Read + Send,
        on_line: impl FnMut(&str) + Send,
    ) -> io::Result<Outcome> {
        self.watching(stop, |stop| self.game.wait_following(stop, log, on_line))
    }

    /// [`Game::stop`].
    pub fn stop(&self) -> io::Result<Outcome> {
        self.wait(&AtomicBool::new(true))
    }

    /// Runs `wait` with a flag that turns true once `stop` does or a stop request names this game, then removes
    /// the record and the request once the game has ended. A game a SIGINT ended counts as stopped once `stop` is
    /// true.
    fn watching(
        &self,
        stop: &AtomicBool,
        wait: impl FnOnce(&AtomicBool) -> io::Result<Outcome>,
    ) -> io::Result<Outcome> {
        let stopping = AtomicBool::new(false);
        let ended = AtomicBool::new(false);
        let outcome = thread::scope(|scope| {
            scope.spawn(|| {
                while !ended.load(Ordering::SeqCst) {
                    if stop.load(Ordering::SeqCst) || self.asked_to_stop() {
                        stopping.store(true, Ordering::SeqCst);
                        return;
                    }
                    thread::sleep(OWNER_POLL);
                }
            });
            let outcome = wait(&stopping);
            ended.store(true, Ordering::SeqCst);
            outcome
        });
        if outcome.is_ok() {
            self.clear();
        }
        // The game starts in bmac's process group and moves to its own a moment later, so the Ctrl+C that set `stop`
        // can have ended it before any stop was sent.
        let interrupted = Outcome::Crashed(Crash::Signal(Signal::INT.as_raw()));
        outcome.map(|outcome| {
            if outcome == interrupted && stop.load(Ordering::SeqCst) {
                Outcome::Stopped
            } else {
                outcome
            }
        })
    }

    fn asked_to_stop(&self) -> bool {
        read_json::<StopRequest>(&self.data_dir, STOP_FILE)
            .ok()
            .flatten()
            .is_some_and(|request| self.is_for_this_game(&request))
    }

    fn is_for_this_game(&self, request: &StopRequest) -> bool {
        request.pid == self.record.pid && request.started == self.record.started
    }

    /// Removes the record and the request if they are still this game's. A record left behind is stale, and the
    /// next look at it removes it.
    fn clear(&self) {
        let Ok(_lock) = Lock::take(&self.data_dir) else {
            return;
        };
        if read_record(&self.data_dir).ok().flatten().as_ref() == Some(&self.record) {
            let _ = fs::remove_file(self.data_dir.join(RUNNING_FILE));
        }
        let request = read_json::<StopRequest>(&self.data_dir, STOP_FILE);
        if request
            .ok()
            .flatten()
            .is_some_and(|request| self.is_for_this_game(&request))
        {
            let _ = fs::remove_file(self.data_dir.join(STOP_FILE));
        }
    }
}

/// Stops the running game, whichever bmac process started it, and returns its record once it is gone, or `None`
/// when no game runs.
pub fn stop_running(data_dir: &Path) -> Result<Option<RunningGame>, LaunchError> {
    stop_running_with(data_dir, STOP_GRACE, STOP_SLACK)
}

fn stop_running_with(
    data_dir: &Path,
    grace: Duration,
    slack: Duration,
) -> Result<Option<RunningGame>, LaunchError> {
    let Some(game) = running(data_dir)? else {
        return Ok(None);
    };
    if owner_alive(&game)? {
        let request = StopRequest {
            pid: game.pid,
            started: game.started.clone(),
        };
        write_atomic(data_dir, STOP_FILE, &request)?;
        let deadline = Instant::now() + grace + slack;
        loop {
            if !still_running(data_dir, &game)? {
                return Ok(Some(game));
            }
            if !owner_alive(&game)? || Instant::now() >= deadline {
                break;
            }
            thread::sleep(STOPPER_POLL);
        }
    }
    stop_unowned(data_dir, &game, grace, slack)?;
    Ok(Some(game))
}

/// The stop of [`Game::stop`] for a game this process did not start: SIGTERM to its process group, SIGKILL after
/// `grace`, each only while the record is live. A child the game leaves behind once it has ended is not killed:
/// with the game's pid no longer checked, its group id could name another process's group.
fn stop_unowned(
    data_dir: &Path,
    game: &RunningGame,
    grace: Duration,
    slack: Duration,
) -> Result<(), LaunchError> {
    let began = Instant::now();
    let mut killed = false;
    signal_if_live(data_dir, game, Signal::TERM)?;
    while is_live(data_dir, game)? {
        let waited = began.elapsed();
        if !killed && waited >= grace {
            signal_if_live(data_dir, game, Signal::KILL)?;
            killed = true;
        }
        if waited >= grace + slack {
            return Err(LaunchError::StillRunning { pid: game.pid });
        }
        thread::sleep(STOPPER_POLL);
    }
    let _lock = Lock::take(data_dir)?;
    if read_record(data_dir)?.as_ref() == Some(game) {
        fs::remove_file(data_dir.join(RUNNING_FILE))
            .map_err(|source| write_error(&data_dir.join(RUNNING_FILE), source))?;
    }
    Ok(())
}

/// Whether the record still names `game` and `game` is live.
fn still_running(data_dir: &Path, game: &RunningGame) -> Result<bool, LaunchError> {
    Ok(running(data_dir)?.as_ref() == Some(game))
}

fn signal_if_live(data_dir: &Path, game: &RunningGame, signal: Signal) -> Result<(), LaunchError> {
    if !is_live(data_dir, game)? {
        return Ok(());
    }
    let group = i32::try_from(game.pid)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or(LaunchError::StillRunning { pid: game.pid })?;
    match kill_process_group(group, signal) {
        Ok(()) | Err(Errno::SRCH) => Ok(()),
        Err(errno) => Err(LaunchError::ProcessCheck(errno.into())),
    }
}

/// Under the lock: the record if it is live, else none, removing a stale one.
fn live_or_cleared(data_dir: &Path) -> Result<Option<RunningGame>, LaunchError> {
    let Some(record) = read_record(data_dir)? else {
        return Ok(None);
    };
    if is_live(data_dir, &record)? {
        return Ok(Some(record));
    }
    let path = data_dir.join(RUNNING_FILE);
    match fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(write_error(&path, error)),
        _ => Ok(None),
    }
}

fn read_record(data_dir: &Path) -> Result<Option<RunningGame>, LaunchError> {
    let record = read_json::<RunningGame>(data_dir, RUNNING_FILE)?;
    match record {
        Some(record) if record.schema != SCHEMA => Err(LaunchError::BadRunningRecord {
            path: data_dir.join(RUNNING_FILE),
            reason: format!("schema {} is not {SCHEMA}", record.schema),
        }),
        record => Ok(record),
    }
}

/// `name` in the data folder, parsed, or none when it does not exist.
///
/// A game's owner removes its record while other processes read it, so the open alone decides whether the file is
/// there and is no link. A look at the path before it could be out of date by the time the file is opened.
fn read_json<T: for<'de> Deserialize<'de>>(
    data_dir: &Path,
    name: &str,
) -> Result<Option<T>, LaunchError> {
    let path = data_dir.join(name);
    match fs::symlink_metadata(data_dir) {
        Ok(meta) if meta.is_symlink() => {
            return Err(LaunchError::LinkedRunningRecord(data_dir.to_path_buf()));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(bad_record(&path, error)),
    }
    #[cfg(test)]
    tests::before_open(&path);
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut file = match rustix::fs::open(&path, flags, Mode::empty()) {
        Ok(fd) => File::from(fd),
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP) => return Err(LaunchError::LinkedRunningRecord(path)),
        Err(errno) => return Err(bad_record(&path, io::Error::from(errno))),
    };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| bad_record(&path, error))?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| bad_record(&path, error))
}

fn bad_record(path: &Path, reason: impl ToString) -> LaunchError {
    LaunchError::BadRunningRecord {
        path: path.to_path_buf(),
        reason: reason.to_string(),
    }
}

/// Tells apart the temp files of two writes in one process; the pid tells apart two processes.
static TEMP_COUNT: AtomicU64 = AtomicU64::new(0);

/// Writes `value` to a temp file readable by the user only, then renames it over `name`. A link at `name` is
/// replaced, never written through.
fn write_atomic(data_dir: &Path, name: &str, value: &impl Serialize) -> Result<(), LaunchError> {
    let path = data_dir.join(name);
    let mut bytes =
        serde_json::to_vec(value).map_err(|error| write_error(&path, io::Error::other(error)))?;
    bytes.push(b'\n');
    let temp = data_dir.join(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        TEMP_COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let written = write_new(&temp, &bytes).and_then(|()| fs::rename(&temp, &path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written.map_err(|source| write_error(&path, source))
}

/// A temp file left by a process that died with the same pid is removed first; `create_new` then never writes
/// through a link at that name.
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// An exclusive `flock` on the data folder's lock file, released when dropped.
struct Lock {
    _fd: OwnedFd,
}

impl Lock {
    /// Waits for the lock. The file is opened close-on-exec, so a game started under the lock never holds it.
    fn take(data_dir: &Path) -> Result<Self, LaunchError> {
        Self::take_waiting(data_dir, || {})
    }

    /// [`Lock::take`], calling `waiting` once first if the lock is held and the take has to wait.
    fn take_waiting(data_dir: &Path, waiting: impl FnOnce()) -> Result<Self, LaunchError> {
        if fs::symlink_metadata(data_dir).is_ok_and(|meta| meta.is_symlink()) {
            return Err(LaunchError::LinkedRunningRecord(data_dir.to_path_buf()));
        }
        let path = data_dir.join(LOCK_FILE);
        let flags = OFlags::CREATE | OFlags::RDWR | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let fd = match rustix::fs::open(&path, flags, Mode::RUSR | Mode::WUSR) {
            Ok(fd) => fd,
            Err(Errno::LOOP) => return Err(LaunchError::LinkedRunningRecord(path)),
            Err(errno) => return Err(write_error(&path, errno.into())),
        };
        let locked = match flock(&fd, FlockOperation::NonBlockingLockExclusive) {
            Err(Errno::WOULDBLOCK) => {
                waiting();
                flock(&fd, FlockOperation::LockExclusive)
            }
            other => other,
        };
        locked.map_err(|errno| write_error(&path, errno.into()))?;
        Ok(Self { _fd: fd })
    }
}

/// Whether `record`'s pid runs the helper bundle's executable and started when the record says.
fn is_live(data_dir: &Path, record: &RunningGame) -> Result<bool, LaunchError> {
    let expected = gamebundle::Part::Executable.path(&gamebundle::bundle_dir(data_dir));
    let found = probe(record.pid).map_err(LaunchError::ProcessCheck)?;
    Ok(found.is_some_and(|process| {
        !record.started.is_empty()
            && process.started == record.started
            && process.executable == ps_text(expected.as_os_str().as_encoded_bytes())
    }))
}

/// Whether the process that started `game` still runs: its pid has the start time the record gives.
fn owner_alive(game: &RunningGame) -> Result<bool, LaunchError> {
    let found = probe(game.owner).map_err(LaunchError::ProcessCheck)?;
    Ok(found.is_some_and(|process| {
        !game.owner_started.is_empty() && process.started == game.owner_started
    }))
}

/// What `ps` says of one process.
#[derive(Debug, PartialEq, Eq)]
struct Process {
    /// `ps -o lstart`, in UTC.
    started: String,
    /// `ps -o comm`: the process's argv[0], as [`ps_text`] encodes it. A zombie's is `<defunct>`; a script's is
    /// its interpreter's path, which the kernel puts first.
    executable: Vec<u8>,
}

/// The process `pid`, or none when there is no such process. Pids 0 and 1, and those past `i32::MAX`, are never
/// a game's, and are never looked up.
fn probe(pid: u32) -> io::Result<Option<Process>> {
    probe_with(Path::new(PS), pid)
}

/// [`probe`] through the `ps` at `ps`. `ps` exits 1 with no output for a pid that names no process; any other
/// failure, or output on stderr, is an error, never a process that is gone.
///
/// The terminal sends Ctrl+C to all of bmac's process group, so `ps` runs in one of its own. It starts in bmac's and
/// moves a moment later, so a Ctrl+C in between still ends it. That says nothing about `pid`, so `ps` is asked again,
/// [`PS_TRIES`] times in all.
fn probe_with(ps: &Path, pid: u32) -> io::Result<Option<Process>> {
    if pid <= 1 || i32::try_from(pid).is_err() {
        return Ok(None);
    }
    let mut command = Command::new(ps);
    command
        .args(["-p", &pid.to_string(), "-o", "lstart=", "-o", "comm="])
        .env_clear()
        .envs(PS_ENV)
        .process_group(0)
        .stdin(Stdio::null());
    let mut output = command.output()?;
    for _ in 1..PS_TRIES {
        if output.status.signal() != Some(Signal::INT.as_raw()) {
            break;
        }
        output = command.output()?;
    }
    let gone = output.status.code() == Some(1) && output.stderr.is_empty();
    if output.stdout.is_empty() && gone {
        return Ok(None);
    }
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(io::Error::other(format!(
            "ps failed for pid {pid} ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    parse_ps(&output.stdout).map(Some).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unexpected ps output for pid {pid}"),
        )
    })
}

/// Splits `ps -o lstart= -o comm=` output: five tokens of start time, then the executable to the end of the line.
fn parse_ps(output: &[u8]) -> Option<Process> {
    let line = output.strip_suffix(b"\n").unwrap_or(output);
    let mut at = 0;
    let mut tokens = Vec::with_capacity(LSTART_TOKENS);
    for _ in 0..LSTART_TOKENS {
        while line.get(at) == Some(&b' ') {
            at += 1;
        }
        let start = at;
        while line.get(at).is_some_and(|&b| b != b' ') {
            at += 1;
        }
        if start == at {
            return None;
        }
        tokens.push(String::from_utf8_lossy(&line[start..at]).into_owned());
    }
    while line.get(at) == Some(&b' ') {
        at += 1;
    }
    let executable = line[at..].to_vec();
    if executable.is_empty() {
        return None;
    }
    Some(Process {
        started: tokens.join(" "),
        executable,
    })
}

/// `path` as `ps -o comm` prints it in the C locale: tab and newline as three-digit octal after a backslash,
/// other control characters as `^X`, bytes past ASCII as `M-` or `M^` followed by the low seven bits, everything
/// else as it is.
fn ps_text(path: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(path.len());
    for &byte in path {
        if byte == b'\t' || byte == b'\n' {
            text.extend_from_slice(format!("\\{byte:03o}").as_bytes());
            continue;
        }
        let low = byte & 0x7f;
        if byte & 0x80 != 0 {
            text.push(b'M');
            if !is_control(low) {
                text.push(b'-');
            }
        }
        if is_control(low) {
            text.push(b'^');
            text.push(if low == 0x7f { b'?' } else { low + b'@' });
        } else {
            text.push(low);
        }
    }
    text
}

fn is_control(byte: u8) -> bool {
    byte < 0x20 || byte == 0x7f
}
