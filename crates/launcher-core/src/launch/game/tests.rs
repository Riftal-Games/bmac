use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, WaitId, WaitIdOptions, getpgid, test_kill_process, waitid};

use super::*;

/// Short enough to keep the tests quick, long enough for `/bin/sh` to run its trap.
const GRACE: Duration = Duration::from_millis(500);

/// How long a stand-in may take beyond the grace period before a test calls the stop late.
const SLACK: Duration = Duration::from_secs(5);

/// Removes a test's scratch folder when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(test: &str) -> Scratch {
    let dir = std::env::temp_dir()
        .join(format!("bmac-game-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

/// A stand-in client: a `/bin/sh` script with `body`. It sleeps in short steps, because `sh` runs a trap only
/// once the command in front of it returns.
fn stand_in(dir: &Path, body: &str) -> Command {
    let path = dir.join("client");
    fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    Command::new(path)
}

fn start(dir: &Path, body: &str) -> Game {
    Game::start(stand_in(dir, body), GRACE).unwrap()
}

fn running(pid: u32) -> bool {
    test_kill_process(Pid::from_raw(pid as i32).unwrap()).is_ok()
}

/// Waits until `path` exists, so a test signals a stand-in only once its trap is set.
fn wait_for(path: &Path) {
    let deadline = Instant::now() + SLACK;
    while !path.exists() {
        assert!(
            Instant::now() < deadline,
            "{} never appeared",
            path.display()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

/// Blocks until this process's child `pid` has exited, and leaves it unreaped.
fn wait_until_exited(pid: u32) {
    let pid = Pid::from_raw(pid as i32).unwrap();
    waitid(
        WaitId::Pid(pid),
        WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
    )
    .unwrap();
}

/// Puts a process that has already exited into `game`'s group, unreaped until the returned child is waited on. A
/// stopped client leaves an orphaned zombie behind for launchd to reap at a time no test controls; this zombie's
/// parent is the test, so it stays in the group for as long as the test needs it.
fn zombie_in_group(game: &Game) -> Child {
    let zombie = Command::new("/usr/bin/true")
        .process_group(game.pid() as i32)
        .spawn()
        .unwrap();
    wait_until_exited(zombie.id());
    zombie
}

fn finished(code: &str) -> Outcome {
    let s = scratch(&format!("exit-{code}"));
    start(&s.0, &format!("exit {code}\n"))
        .wait(&AtomicBool::new(false))
        .unwrap()
}

#[test]
fn exit_0_is_quit() {
    assert_eq!(finished("0"), Outcome::Quit);
    assert_eq!(Outcome::Quit.name(), "quit");
}

#[test]
fn exit_51_is_incompatible() {
    assert_eq!(finished("51"), Outcome::Incompatible);
    assert_eq!(Outcome::Incompatible.name(), "incompatible");
}

#[test]
fn another_exit_code_is_crashed() {
    for code in [1, 3, 50, 52, 255] {
        assert_eq!(
            finished(&code.to_string()),
            Outcome::Crashed(Crash::Code(code))
        );
    }
    assert_eq!(Outcome::Crashed(Crash::Code(3)).name(), "crashed");
}

#[test]
fn each_outcome_reads_as_its_name_then_what_happened() {
    assert_eq!(Outcome::Quit.to_string(), "quit");
    assert_eq!(Outcome::Stopped.to_string(), "stopped");
    assert_eq!(
        Outcome::Incompatible.to_string(),
        "incompatible: the game library did not load (exit code 51)"
    );
    assert_eq!(
        Outcome::Crashed(Crash::Code(3)).to_string(),
        "crashed: the game exited with code 3"
    );
    assert_eq!(
        Outcome::Crashed(Crash::Signal(9)).to_string(),
        "crashed: the game was ended by signal 9"
    );
}

#[test]
fn a_signal_from_elsewhere_is_crashed() {
    let s = scratch("signal");
    for (signal, number) in [("KILL", 9), ("TERM", 15)] {
        let outcome = start(&s.0, &format!("kill -{signal} $$\nsleep 5\n"))
            .wait(&AtomicBool::new(false))
            .unwrap();
        assert_eq!(outcome, Outcome::Crashed(Crash::Signal(number)), "{signal}");
    }
}

#[test]
fn a_client_that_quits_on_sigterm_is_stopped_within_the_grace_period() {
    let s = scratch("quits");
    let ready = s.0.join("ready");
    let got = s.0.join("got-term");
    let game = start(
        &s.0,
        &format!(
            "trap 'touch {}; exit 0' TERM\ntouch {}\nwhile :; do sleep 0.05; done\n",
            got.display(),
            ready.display()
        ),
    );
    wait_for(&ready);
    let begun = Instant::now();
    assert_eq!(game.stop().unwrap(), Outcome::Stopped);
    assert!(begun.elapsed() < GRACE, "{:?}", begun.elapsed());
    assert!(got.exists(), "the stand-in never saw SIGTERM");
    assert!(!running(game.pid()));
}

#[test]
fn a_client_that_ignores_sigterm_is_killed_after_the_grace_period() {
    let s = scratch("hangs");
    let ready = s.0.join("ready");
    let game = start(
        &s.0,
        &format!(
            "trap '' TERM\ntouch {}\nwhile :; do sleep 0.05; done\n",
            ready.display()
        ),
    );
    wait_for(&ready);
    let begun = Instant::now();
    assert_eq!(game.stop().unwrap(), Outcome::Stopped);
    let took = begun.elapsed();
    assert!(
        took >= GRACE,
        "killed after {took:?}, before the grace period"
    );
    assert!(took < GRACE + SLACK, "{took:?}");
    assert!(!running(game.pid()));
}

#[test]
fn the_kill_reaches_what_the_client_started() {
    let s = scratch("group");
    let child_pid = s.0.join("child-pid");
    let game = start(
        &s.0,
        &format!(
            "trap '' TERM\nsleep 30 &\necho $! > {}\nwait\n",
            child_pid.display()
        ),
    );
    wait_for(&child_pid);
    let child: u32 = loop {
        if let Ok(pid) = fs::read_to_string(&child_pid).unwrap().trim().parse() {
            break pid;
        }
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(game.stop().unwrap(), Outcome::Stopped);
    let deadline = Instant::now() + SLACK;
    while running(child) {
        assert!(Instant::now() < deadline, "the client's own child survived");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_set_stop_flag_stops_the_client_a_waiter_is_waiting_on() {
    let s = scratch("flag");
    let game = Arc::new(start(&s.0, "while :; do sleep 0.05; done\n"));
    let stop = Arc::new(AtomicBool::new(false));
    let waiter = {
        let (game, stop) = (Arc::clone(&game), Arc::clone(&stop));
        thread::spawn(move || game.wait(&stop).unwrap())
    };
    thread::sleep(Duration::from_millis(100));
    assert!(!waiter.is_finished());
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(waiter.join().unwrap(), Outcome::Stopped);
}

#[test]
fn a_stop_from_another_thread_ends_the_wait_with_stopped() {
    let s = scratch("other-thread");
    let game = Arc::new(start(&s.0, "while :; do sleep 0.05; done\n"));
    let waiter = {
        let game = Arc::clone(&game);
        thread::spawn(move || game.wait(&AtomicBool::new(false)).unwrap())
    };
    thread::sleep(Duration::from_millis(100));
    assert_eq!(game.stop().unwrap(), Outcome::Stopped);
    assert_eq!(waiter.join().unwrap(), Outcome::Stopped);
}

#[test]
fn a_stop_ends_as_stopped_when_the_client_leaves_only_a_zombie_in_its_group() {
    let s = scratch("zombie-left");
    let ready = s.0.join("ready");
    let game = start(
        &s.0,
        &format!(
            "trap 'exit 0' TERM\ntouch {}\nwhile :; do sleep 0.05; done\n",
            ready.display()
        ),
    );
    wait_for(&ready);
    let mut zombie = zombie_in_group(&game);
    let stopped = game.stop();
    zombie.wait().unwrap();
    assert_eq!(stopped.unwrap(), Outcome::Stopped);
}

#[test]
fn a_signal_to_a_group_whose_client_exited_unreaped_is_no_error() {
    let s = scratch("exited-unreaped");
    let game = start(&s.0, "exit 0\n");
    let mut zombie = zombie_in_group(&game);
    wait_until_exited(game.pid());
    let signalled = game.signal(&game.lock(), Signal::TERM);
    zombie.wait().unwrap();
    signalled.unwrap();
    assert_eq!(game.wait(&AtomicBool::new(false)).unwrap(), Outcome::Quit);
}

#[test]
fn a_permission_error_while_the_client_runs_is_an_error() {
    let error = settle(Err(Errno::PERM), || Ok(false)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(settle(Err(Errno::PERM), || Ok(true)).is_ok());
    assert!(settle(Err(Errno::INVAL), || Ok(true)).is_err());
    assert!(settle(Ok(()), || unreachable!()).is_ok());
    assert!(settle(Err(Errno::SRCH), || unreachable!()).is_ok());
}

#[test]
fn the_client_counts_as_exited_only_once_it_has() {
    let s = scratch("exited");
    let ready = s.0.join("ready");
    let game = start(
        &s.0,
        &format!(
            "trap 'exit 0' TERM\ntouch {}\nwhile :; do sleep 0.05; done\n",
            ready.display()
        ),
    );
    wait_for(&ready);
    assert!(!game.client_exited(&game.lock()).unwrap());
    kill_process_group(Pid::from_raw(game.pid() as i32).unwrap(), Signal::TERM).unwrap();
    wait_until_exited(game.pid());
    assert!(game.client_exited(&game.lock()).unwrap());
    assert_eq!(game.wait(&AtomicBool::new(false)).unwrap(), Outcome::Quit);
    assert!(game.client_exited(&game.lock()).unwrap());
}

#[test]
fn stopping_a_client_that_already_exited_reports_how_it_exited() {
    let s = scratch("after-exit");
    let game = start(&s.0, "exit 3\n");
    assert_eq!(
        game.wait(&AtomicBool::new(false)).unwrap(),
        Outcome::Crashed(Crash::Code(3))
    );
    assert_eq!(game.stop().unwrap(), Outcome::Crashed(Crash::Code(3)));
}

#[test]
fn the_client_runs_in_its_own_process_group() {
    let s = scratch("own-group");
    let game = start(&s.0, "while :; do sleep 0.05; done\n");
    let pid = Pid::from_raw(game.pid() as i32).unwrap();
    assert_eq!(getpgid(Some(pid)).unwrap(), pid);
    assert_ne!(getpgid(None).unwrap(), pid);
    game.stop().unwrap();
}

#[test]
fn dropping_the_handle_leaves_the_client_running() {
    let s = scratch("drop");
    let ticks = s.0.join("ticks");
    let game = start(
        &s.0,
        &format!(
            "while :; do echo . >> {}; sleep 0.05; done\n",
            ticks.display()
        ),
    );
    let pid = game.pid();
    wait_for(&ticks);
    drop(game);
    let size = || fs::metadata(&ticks).unwrap().len();
    let at_drop = size();
    thread::sleep(Duration::from_millis(300));
    let later = size();
    rustix::process::kill_process_group(
        Pid::from_raw(pid as i32).unwrap(),
        rustix::process::Signal::KILL,
    )
    .unwrap();
    assert!(
        later > at_drop,
        "the client stopped writing once the handle was dropped"
    );
}

#[test]
fn a_stop_kills_what_the_client_left_behind_when_it_quit() {
    let s = scratch("left-behind");
    let child_pid = s.0.join("child-pid");
    // A stop that reached the kill path would take the whole grace period; one this long keeps a loaded machine's
    // slow trap from looking like that.
    let grace = Duration::from_secs(5);
    // The child starts while TERM is ignored, so it is left behind. The exit trap is set before the pid file is
    // written: the test stops the game as soon as it reads that file, and a TERM caught in between would be ignored.
    let client = stand_in(
        &s.0,
        &format!(
            "trap '' TERM\nsleep 30 &\ntrap 'exit 0' TERM\necho $! > {}\n\
             while :; do sleep 0.05; done\n",
            child_pid.display()
        ),
    );
    let game = Game::start(client, grace).unwrap();
    wait_for(&child_pid);
    let child: u32 = loop {
        if let Ok(pid) = fs::read_to_string(&child_pid).unwrap().trim().parse() {
            break pid;
        }
        thread::sleep(Duration::from_millis(10));
    };
    let begun = Instant::now();
    assert_eq!(game.stop().unwrap(), Outcome::Stopped);
    assert!(begun.elapsed() < grace, "{:?}", begun.elapsed());
    let deadline = Instant::now() + Duration::from_secs(2);
    while running(child) {
        if Instant::now() > deadline {
            let _ = rustix::process::kill_process(
                Pid::from_raw(child as i32).unwrap(),
                rustix::process::Signal::KILL,
            );
            panic!("the process the client left behind survived the stop");
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_client_that_cannot_start_is_an_error() {
    let missing = Command::new("/nonexistent/bmac-client");
    assert!(Game::start(missing, GRACE).is_err());
}
