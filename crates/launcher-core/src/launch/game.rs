//! A started game: wait for it, stop it, and say how it ended.
//!
//! The client runs in its own process group, so a terminal's Ctrl+C reaches only the launcher, which stops the game
//! through [`Game::stop`]. Dropping a [`Game`] leaves the client running: quitting bmac does not end the game.

#[cfg(test)]
mod tests;

use std::fmt;
use std::io::{self, Read};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rustix::io::Errno;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};

/// How long a stop waits for the client to quit after SIGTERM before killing it. bedrock-mc's quit watchdog
/// allows 30 s; 10 s is enough for upstream's client to save and quit, and a client that hangs at 100% CPU
/// instead of exiting (ADR-010) is killed after it.
pub const STOP_GRACE: Duration = Duration::from_secs(10);

/// The client's exit code when `libminecraftpe.so` did not load (docs/upstream/client-cli.md, "Exit codes").
pub const INCOMPATIBLE_EXIT: i32 = 51;

/// How often a wait looks at the client and the stop flag.
const POLL: Duration = Duration::from_millis(20);

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The player quit: exit code 0.
    Quit,
    /// bmac stopped it, whatever its exit status.
    Stopped,
    /// The game library did not load: exit code 51.
    Incompatible,
    /// Any other exit code, or a signal bmac did not send.
    Crashed(Crash),
}

/// How a crashed game ended: its exit code, or the signal that ended it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crash {
    Code(i32),
    Signal(i32),
}

impl Outcome {
    /// `quit`, `stopped`, `incompatible` or `crashed`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Quit => "quit",
            Self::Stopped => "stopped",
            Self::Incompatible => "incompatible",
            Self::Crashed(_) => "crashed",
        }
    }

    fn of(status: ExitStatus, stopping: bool) -> Self {
        if stopping {
            return Self::Stopped;
        }
        match (status.code(), status.signal()) {
            (Some(0), _) => Self::Quit,
            (Some(INCOMPATIBLE_EXIT), _) => Self::Incompatible,
            (Some(code), _) => Self::Crashed(Crash::Code(code)),
            (None, Some(signal)) => Self::Crashed(Crash::Signal(signal)),
            (None, None) => Self::Crashed(Crash::Code(-1)),
        }
    }
}

/// `quit`, `stopped`, or the outcome's name followed by what happened, for a line such as `bmac: crashed: the game
/// exited with code 3`.
impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.name();
        match self {
            Self::Quit | Self::Stopped => f.write_str(name),
            Self::Incompatible => write!(
                f,
                "{name}: the game library did not load (exit code {INCOMPATIBLE_EXIT})"
            ),
            Self::Crashed(Crash::Code(code)) => {
                write!(f, "{name}: the game exited with code {code}")
            }
            Self::Crashed(Crash::Signal(signal)) => {
                write!(f, "{name}: the game was ended by signal {signal}")
            }
        }
    }
}

/// A started client. Waits and stops may come from several threads at once.
pub struct Game {
    pid: u32,
    grace: Duration,
    state: Mutex<State>,
}

struct State {
    child: Child,
    outcome: Option<Outcome>,
    term_sent: Option<Instant>,
    killed: bool,
}

impl Game {
    /// Starts `command` in a process group of its own, with no input. A stop gives it `grace` to quit before it
    /// is killed.
    pub fn start(mut command: Command, grace: Duration) -> io::Result<Self> {
        let child = command.process_group(0).stdin(Stdio::null()).spawn()?;
        Ok(Self {
            pid: child.id(),
            grace,
            state: Mutex::new(State {
                child,
                outcome: None,
                term_sent: None,
                killed: false,
            }),
        })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Waits for the client to end. Once `stop` reads true, stops it as [`Game::stop`] does.
    pub fn wait(&self, stop: &AtomicBool) -> io::Result<Outcome> {
        loop {
            {
                let mut state = self.lock();
                if let Some(outcome) = self.step(&mut state)? {
                    return Ok(outcome);
                }
                if stop.load(Ordering::SeqCst) && state.term_sent.is_none() {
                    self.signal(&state, Signal::TERM)?;
                    state.term_sent = Some(Instant::now());
                }
            }
            thread::sleep(POLL);
        }
    }

    /// [`Game::wait`], while [`follow`](super::follow) hands each line of `log` to `on_line`. Returns once the game
    /// has ended and the log is read to its end. An error from the wait comes first; a failed read ends only the
    /// follow, and is returned once the game has ended.
    pub fn wait_following(
        &self,
        stop: &AtomicBool,
        log: impl Read + Send,
        on_line: impl FnMut(&str) + Send,
    ) -> io::Result<Outcome> {
        let exited = AtomicBool::new(false);
        thread::scope(|scope| {
            let follower = scope.spawn(|| super::follow(log, &exited, on_line));
            let outcome = self.wait(stop);
            exited.store(true, Ordering::SeqCst);
            let followed = follower
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            let outcome = outcome?;
            followed?;
            Ok(outcome)
        })
    }

    /// Sends SIGTERM to the client and everything it started, kills them if the client has not exited after the
    /// grace period, and returns once the client is gone. A client that already ended keeps its outcome.
    pub fn stop(&self) -> io::Result<Outcome> {
        self.wait(&AtomicBool::new(true))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reaps the client if it ended, and kills it once the grace period after SIGTERM has passed. Signals go out
    /// only under the lock. Before the reap the client's pid cannot belong to another process. After a stop's reap
    /// the group is killed once more, for anything the client left behind: its id cannot be reused while a member
    /// remains, and with none left the kill finds nothing.
    fn step(&self, state: &mut State) -> io::Result<Option<Outcome>> {
        if let Some(outcome) = state.outcome {
            return Ok(Some(outcome));
        }
        if let Some(status) = state.child.try_wait()? {
            let stopping = state.term_sent.is_some();
            let outcome = Outcome::of(status, stopping);
            state.outcome = Some(outcome);
            if stopping {
                self.signal(state, Signal::KILL)?;
            }
            return Ok(Some(outcome));
        }
        if let Some(sent) = state.term_sent
            && !state.killed
            && sent.elapsed() >= self.grace
        {
            self.signal(state, Signal::KILL)?;
            state.killed = true;
        }
        Ok(None)
    }

    /// Whether the client has exited, reaped or not. It looks without reaping, so the client's pid stays its own
    /// until [`Game::step`] reaps it and sweeps the group under the same lock.
    fn client_exited(&self, state: &State) -> io::Result<bool> {
        if state.outcome.is_some() {
            return Ok(true);
        }
        let pid = i32::try_from(self.pid)
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        Ok(waitid(WaitId::Pid(pid), options)?.is_some())
    }

    /// Sends `signal` to the client's group. The group holds only the client and what it started, all running as
    /// this user, so while the client lives the signal reaches it: an EPERM then is a real permission error.
    fn signal(&self, state: &State, signal: Signal) -> io::Result<()> {
        let group = i32::try_from(self.pid)
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        settle(kill_process_group(group, signal), || {
            self.client_exited(state)
        })
    }
}

/// Reads a group signal's result. XNU's killpg answers EPERM, not ESRCH, when every process left in the group is a
/// zombie, as when the client and what it started die between a `try_wait` and the signal, or the client's orphaned
/// children wait for launchd to reap them after the client's reap. So EPERM counts as an empty group once the
/// client has exited, and `client_exited` is asked only then.
fn settle(
    sent: Result<(), Errno>,
    client_exited: impl FnOnce() -> io::Result<bool>,
) -> io::Result<()> {
    match sent {
        Ok(()) | Err(Errno::SRCH) => Ok(()),
        Err(Errno::PERM) if client_exited()? => Ok(()),
        Err(errno) => Err(errno.into()),
    }
}
