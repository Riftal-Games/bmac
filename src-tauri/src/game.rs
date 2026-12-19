//! Game commands over launcher-core's launch module: the same check, start and stop as `bmac launch` and `bmac
//! stop`. Each command reads the data folder and the engine folder and passes them to a `*_from` function, which the
//! tests call with temp folders.
//!
//! A started game's `Playing` is held on a thread of its own until the game ends, which reaps it. Quitting bmac
//! leaves the game running; its log file and running record go on without the app.

use std::fs::File;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use launcher_core::launch::{self, LaunchError, Outcome, Playing};
use launcher_core::paths;
use serde::Serialize;
use tauri::WebviewWindow;
use tauri::ipc::Channel;

use crate::ipc::{self, ErrorKind};

#[cfg(test)]
mod tests;

/// Whether a profile's game can start now, as a fixed state the UI turns into Play, Stop or a greyed Play.
/// It names no file and no path: `bmac launch <id> --check` names the file for a developer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GameState {
    Ready,
    NoVersion,
    NotInstalled,
    /// bmac does not know how to start this game version.
    NoRecipe,
    /// The engine is not built, or not the build bmac expects.
    EngineMissing,
    /// A launch file is missing.
    FilesMissing,
    /// A launch file is not the build bmac expects, or a file the launch must not find is there.
    FilesWrong,
    /// A game runs, this profile's or another's; one runs at a time.
    Playing {
        #[serde(rename = "profileId")]
        profile_id: String,
    },
}

/// The same answer as `bmac launch <profile_id> --check`, as a state.
#[tauri::command]
pub async fn game_check(window: WebviewWindow, profile_id: String) -> Result<GameState, ErrorKind> {
    ipc::main_only(window.label())?;
    let data_dir = paths::data_dir().map_err(|_| ErrorKind::Disk)?;
    let engine_dir = match launch::engine_dir() {
        Ok(dir) => dir,
        Err(error) => return refusal(error),
    };
    game_check_from(data_dir, engine_dir, profile_id).await
}

/// Hashing the launch files takes a while, so the check runs on the blocking pool.
async fn game_check_from(
    data_dir: PathBuf,
    engine_dir: PathBuf,
    profile_id: String,
) -> Result<GameState, ErrorKind> {
    ipc::blocking(
        move || match launch::check(&data_dir, &engine_dir, &profile_id) {
            Ok(_) => Ok(GameState::Ready),
            Err(error) => refusal(error),
        },
    )
    .await
}

/// The state for a reason the game cannot start, or the error kind when the reason is not one the player acts on
/// from the profile header. Many reasons hold a path, a file name or the system's text, and none of it passes on.
fn refusal(error: LaunchError) -> Result<GameState, ErrorKind> {
    use LaunchError as E;
    let state = match error {
        E::Playing { profile } => GameState::Playing {
            profile_id: profile,
        },
        E::NoVersion { .. } => GameState::NoVersion,
        E::NotInstalled { .. } => GameState::NotInstalled,
        E::NoRecipe { .. } => GameState::NoRecipe,
        // A graphics folder of the engine's own would be loaded in place of the checked graphics files, so the
        // engine is not the build bmac expects.
        E::EngineNotBuilt { .. } | E::SignInHelperMissing { .. } | E::UncheckedGraphicsFolder => {
            GameState::EngineMissing
        }
        E::MissingFile { .. } => GameState::FilesMissing,
        E::WrongBuild { .. } | E::StrayPatches => GameState::FilesWrong,
        E::UnknownProfile { .. } => return Err(ErrorKind::UnknownProfile),
        E::Profiles(error) => return Err(error.into()),
        E::Versions(_)
        | E::UnreadableFile { .. }
        | E::SocketPathTooLong { .. }
        | E::LinkedRunningRecord(_)
        | E::BadRunningRecord { .. }
        | E::Write { .. } => return Err(ErrorKind::Disk),
        // A broken environment, or a debug build's override set wrong: nothing the player can act on.
        E::RelativeCoreCache
        | E::NoHome
        | E::RelativeGameClient
        | E::GameClientNotExecutable
        | E::GameClientIsScript
        | E::BadHashOverride { .. }
        | E::ProcessCheck(_) => return Err(ErrorKind::Internal),
        // Starting and stopping a game return these; a check never does.
        E::AngleNotAFolder(_)
        | E::LinkedLogFolder(_)
        | E::Bundle(_)
        | E::Start(_)
        | E::StillRunning { .. } => return Err(ErrorKind::Internal),
    };
    Ok(state)
}

/// The error kind of a launch the check refused or that failed to start: the check's state where it has one.
fn launch_error(error: LaunchError) -> ErrorKind {
    let state = match refusal(error) {
        Ok(state) => state,
        Err(kind) => return kind,
    };
    match state {
        GameState::NoVersion => ErrorKind::NoVersion,
        GameState::NotInstalled => ErrorKind::NotInstalled,
        GameState::NoRecipe => ErrorKind::NoRecipe,
        GameState::EngineMissing => ErrorKind::EngineMissing,
        GameState::FilesMissing => ErrorKind::FilesMissing,
        GameState::FilesWrong => ErrorKind::FilesWrong,
        GameState::Playing { .. } => ErrorKind::Playing,
        // `refusal` answers only for an error, never ready.
        GameState::Ready => ErrorKind::Internal,
    }
}

/// The least time between two `log` events. The UI redraws the log on each one.
const LOG_INTERVAL: Duration = Duration::from_millis(100);

/// How long a failed wait for the game rests before it asks again.
const WAIT_RETRY: Duration = Duration::from_millis(200);

/// What the channel of `game_launch` receives, tagged by `event`: `started`, then `log` with the lines the game
/// wrote since the last one, then exactly one `exited`. A line can hold a local path, so the UI shows lines only
/// behind Details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum GameEvent {
    Started,
    Log { lines: Vec<String> },
    Exited { outcome: GameOutcome },
}

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GameOutcome {
    /// The player quit.
    Quit,
    /// A stop ended it: `game_stop` or `bmac stop`.
    Stopped,
    /// The game library did not load: this engine cannot run this game version.
    Incompatible,
    /// Any other exit code, or a signal bmac did not send.
    Crashed,
}

impl From<Outcome> for GameOutcome {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Quit => Self::Quit,
            Outcome::Stopped => Self::Stopped,
            Outcome::Incompatible => Self::Incompatible,
            Outcome::Crashed(_) => Self::Crashed,
        }
    }
}

/// Starts the profile's game, as `bmac launch <profile_id>` does. When the game cannot start, fails with the
/// check's state as the error kind and sends no event. Otherwise resolves once the game has started; its events go
/// on until it ends.
#[tauri::command]
pub async fn game_launch(
    window: WebviewWindow,
    profile_id: String,
    on_event: Channel<GameEvent>,
) -> Result<(), ErrorKind> {
    ipc::main_only(window.label())?;
    let data_dir = paths::data_dir().map_err(|_| ErrorKind::Disk)?;
    let engine_dir = launch::engine_dir().map_err(launch_error)?;
    // A send fails only when the page that made the channel is gone, and the game goes on without it.
    game_launch_from(data_dir, engine_dir, profile_id, move |event| {
        let _ = on_event.send(event);
    })
    .await
}

async fn game_launch_from(
    data_dir: PathBuf,
    engine_dir: PathBuf,
    profile_id: String,
    emit: impl Fn(GameEvent) + Send + Sync + 'static,
) -> Result<(), ErrorKind> {
    let (playing, log) =
        ipc::blocking(move || start(&data_dir, &engine_dir, &profile_id).map_err(launch_error))
            .await?;
    emit(GameEvent::Started);
    tauri::async_runtime::spawn_blocking(move || watch(&playing, log, &emit));
    Ok(())
}

/// `bmac launch`'s steps: check, claim the one game, lay out its files, open its log, and start it. Returns the
/// game and a reader of its log.
fn start(
    data_dir: &Path,
    engine_dir: &Path,
    profile_id: &str,
) -> Result<(Playing, File), LaunchError> {
    let planned = launch::check(data_dir, engine_dir, profile_id)?;
    let claim = launch::claim(data_dir)?;
    launch::prepare(&planned)?;
    let log = launch::open_log(&planned)?;
    let reader = log.reader().map_err(LaunchError::Start)?;
    let playing = claim.start(&planned, &log)?;
    Ok((playing, reader))
}

/// Waits for the game to end, sending the lines it writes to `log` as `log` events, then its `exited` event.
fn watch(playing: &Playing, log: File, emit: &(impl Fn(GameEvent) + Sync)) {
    // A stop reaches the game through launcher-core's stop request, which `game_stop` writes, so this stays false.
    let no_stop = AtomicBool::new(false);
    let (sender, lines) = mpsc::channel();
    let outcome = thread::scope(|scope| {
        scope.spawn(|| batch(lines, LOG_INTERVAL, |lines| emit(GameEvent::Log { lines })));
        // The sender goes with the follow, so the batches end once the log is read to its end.
        let on_line = move |line: &str| {
            let _ = sender.send(line.to_owned());
        };
        playing.wait_following(&no_stop, log, on_line)
    });
    // A failed read of the log ends only the follow, and the game keeps its outcome for the next wait. A failed
    // wait is asked again until the game is reaped, so `exited` always names how it ended.
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(_) => loop {
            match playing.wait(&no_stop) {
                Ok(outcome) => break outcome,
                Err(_) => thread::sleep(WAIT_RETRY),
            }
        },
    };
    emit(GameEvent::Exited {
        outcome: outcome.into(),
    });
}

/// Hands the lines received on `lines` to `send`, at most one batch per `interval`: a line at once when the last
/// batch went out `interval` ago or more, else with the next batch. Returns once `lines` is closed and every line
/// received has gone out.
fn batch(lines: Receiver<String>, interval: Duration, mut send: impl FnMut(Vec<String>)) {
    let mut pending = Vec::new();
    let mut last: Option<Instant> = None;
    let mut open = true;
    while open || !pending.is_empty() {
        let due = last.map(|last| last + interval);
        let now = Instant::now();
        if !pending.is_empty() && due.is_none_or(|due| now >= due) {
            send(mem::take(&mut pending));
            last = Some(Instant::now());
            continue;
        }
        let wait = due.map_or(Duration::ZERO, |due| due.saturating_duration_since(now));
        if !open {
            thread::sleep(wait);
            continue;
        }
        let received = if pending.is_empty() {
            lines.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            lines.recv_timeout(wait)
        };
        match received {
            Ok(line) => {
                pending.push(line);
                pending.extend(lines.try_iter());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => open = false,
        }
    }
}

/// Stops the running game, whichever bmac process started it, as `bmac stop` does, and resolves once it is gone
/// with whether one was running. A game that ignores the stop is killed after launcher-core's grace period, so this
/// can take that long; it runs on the blocking pool. A game this app started also ends with `exited` `stopped`.
#[tauri::command]
pub async fn game_stop(window: WebviewWindow) -> Result<bool, ErrorKind> {
    ipc::main_only(window.label())?;
    let data_dir = paths::data_dir().map_err(|_| ErrorKind::Disk)?;
    game_stop_from(data_dir).await
}

async fn game_stop_from(data_dir: PathBuf) -> Result<bool, ErrorKind> {
    ipc::blocking(move || {
        launch::stop_running(&data_dir)
            .map(|stopped| stopped.is_some())
            .map_err(launch_error)
    })
    .await
}
