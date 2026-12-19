//! A stand-in game client for tests: a debug build with `BMAC_GAME_CLIENT` set to this program starts it in place
//! of the engine, so Play, the log and Stop run without the game or its files.
//!
//! It prints the two lines the real client prints once the game has loaded, then one line a second until SIGTERM,
//! and then exits 0. It takes whatever arguments a launch passes and ignores them.
//!
//! - `FAKE_GAME_EXIT=<code>`: exits with `code` after its first lines.
//! - `FAKE_GAME_IGNORE_TERM=1`: ignores SIGTERM, so only SIGKILL ends it.
//! - `FAKE_GAME_SILENT=1`: prints nothing.

use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use signal_hook::consts::SIGTERM;

const LOADED: &str = "Loaded Minecraft library";
const GL: &str = "[GL] Version: OpenGL ES 3.1 (stand-in)";

const TICK: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(20);

fn main() -> ExitCode {
    let silent = flag("FAKE_GAME_SILENT");
    let ignore_term = flag("FAKE_GAME_IGNORE_TERM");
    let exit = match std::env::var("FAKE_GAME_EXIT") {
        Ok(code) => match code.parse::<u8>() {
            Ok(code) => Some(code),
            Err(_) => {
                eprintln!("fake_game: FAKE_GAME_EXIT must be a number from 0 to 255, not {code:?}");
                return ExitCode::from(2);
            }
        },
        Err(_) => None,
    };

    // Registered before the first line, so a stop that follows the first lines never meets the default action,
    // which would end the process by the signal instead of exit 0. Ignoring SIGTERM is a handler whose flag is
    // never read.
    let term = Arc::new(AtomicBool::new(false));
    if let Err(error) = signal_hook::flag::register(SIGTERM, Arc::clone(&term)) {
        eprintln!("fake_game: could not watch for SIGTERM: {error}");
        return ExitCode::from(2);
    }

    let say = |line: &str| {
        if !silent {
            let mut stdout = io::stdout().lock();
            let _ = writeln!(stdout, "{line}").and_then(|()| stdout.flush());
        }
    };
    say(LOADED);
    say(GL);
    if let Some(code) = exit {
        return ExitCode::from(code);
    }

    let mut ticks = 0u64;
    let mut next = Instant::now() + TICK;
    loop {
        if !ignore_term && term.load(Ordering::SeqCst) {
            return ExitCode::SUCCESS;
        }
        if Instant::now() >= next {
            ticks += 1;
            say(&format!("tick {ticks}"));
            next += TICK;
        }
        thread::sleep(POLL);
    }
}

fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| value == "1")
}
