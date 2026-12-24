use std::cell::RefCell;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::process::Child;
use std::sync::Arc;

use super::*;

/// Short enough to keep the tests quick, long enough for `/bin/sh` to run its trap.
const GRACE: Duration = Duration::from_millis(500);

const PROFILE: &str = "p2";

type BeforeOpen = Box<dyn FnMut(&Path)>;

thread_local! {
    /// What [`before_open`] calls on this thread.
    static BEFORE_OPEN: RefCell<Option<BeforeOpen>> = const { RefCell::new(None) };
}

/// [`read_json`] calls this with the file's path just before it opens the file.
pub(super) fn before_open(path: &Path) {
    BEFORE_OPEN.with_borrow_mut(|act| {
        if let Some(act) = act {
            act(path);
        }
    });
}

/// `read`, with `act` run on every file it reads just before the file is opened.
fn acting_before_open<T>(act: impl FnMut(&Path) + 'static, read: impl FnOnce() -> T) -> T {
    BEFORE_OPEN.set(Some(Box::new(act)));
    let result = read();
    BEFORE_OPEN.set(None);
    result
}

/// Removes a test's scratch folder when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A data folder for one test.
fn scratch(test: &str) -> Scratch {
    let dir = Path::new("/tmp").join(format!("bmac-running-{}-{test}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    Scratch(fs::canonicalize(dir).unwrap())
}

/// A folder shared with other tests could be removed by one while another creates its own in it.
#[test]
fn a_scratch_folder_is_directly_in_tmp_and_removed_at_the_end() {
    let s = scratch("own-folder");
    let dir = s.0.clone();
    assert!(dir.is_dir());
    assert_eq!(dir.parent(), Some(&*fs::canonicalize("/tmp").unwrap()));
    drop(s);
    assert!(!dir.exists());
}

fn bundle_executable(data: &Path) -> PathBuf {
    gamebundle::Part::Executable.path(&gamebundle::bundle_dir(data))
}

/// A stand-in game: the helper bundle's executable, linked to `program`, so the process runs the bundle's
/// executable as a launch's game does. `program` must be a binary, not a script, whose process would run its
/// interpreter.
fn game_command(data: &Path, program: &str, args: &[&str]) -> Command {
    let executable = bundle_executable(data);
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    let _ = fs::remove_file(&executable);
    symlink(program, &executable).unwrap();
    let mut command = Command::new(executable);
    command.args(args);
    command
}

fn log_path(data: &Path) -> PathBuf {
    data.join("logs/p2/20261219T153012Z.log")
}

fn start(data: &Path, program: &str, args: &[&str]) -> Playing {
    claim(data)
        .unwrap()
        .start_command(
            data,
            game_command(data, program, args),
            PROFILE,
            &log_path(data),
            GRACE,
        )
        .unwrap()
}

/// A game that sleeps until it is stopped.
fn sleeping(data: &Path) -> Playing {
    start(data, "/bin/sleep", &["30"])
}

fn record_file(data: &Path) -> PathBuf {
    data.join(RUNNING_FILE)
}

fn record(data: &Path) -> RunningGame {
    read_record(data).unwrap().expect("no record")
}

fn alive(pid: u32) -> bool {
    rustix::process::test_kill_process(Pid::from_raw(pid as i32).unwrap()).is_ok()
}

/// A process that is not the game: `/bin/sleep` started under its own name. Killed when the test ends.
struct Other(Child);

impl Other {
    fn start() -> Self {
        Self(
            Command::new("/bin/sleep")
                .arg("30")
                .spawn()
                .expect("start sleep"),
        )
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }

    fn still_running(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A record naming `pid` with its real start time, written as a launch writes one.
fn write_record_for(data: &Path, pid: u32) -> RunningGame {
    let me = std::process::id();
    let record = RunningGame {
        schema: SCHEMA,
        pid,
        started: probe(pid).unwrap().unwrap().started,
        profile: PROFILE.to_owned(),
        log: log_path(data),
        owner: me,
        owner_started: probe(me).unwrap().unwrap().started,
    };
    write_atomic(data, RUNNING_FILE, &record).unwrap();
    record
}

#[test]
fn no_record_means_no_game() {
    let s = scratch("none");
    assert_eq!(running(&s.0).unwrap(), None);
    assert_eq!(running(&s.0.join("missing")).unwrap(), None);
    assert_eq!(stop_running(&s.0).unwrap(), None);
}

#[test]
fn a_started_game_is_recorded_while_it_lives_and_the_record_removed_when_it_ends() {
    let s = scratch("recorded");
    let game = sleeping(&s.0);
    let found = running(&s.0).unwrap().expect("no running game");
    assert_eq!(found.pid(), game.pid());
    assert_eq!(found.profile(), PROFILE);
    assert_eq!(found.log(), log_path(&s.0));
    assert_eq!(found.owner, std::process::id());
    let meta = fs::symlink_metadata(record_file(&s.0)).unwrap();
    assert!(meta.is_file());
    assert_eq!(meta.mode() & 0o777, 0o600);
    let text = fs::read_to_string(record_file(&s.0)).unwrap();
    assert!(text.contains(&format!("\"pid\":{}", game.pid())), "{text}");
    assert!(text.contains("\"profile\":\"p2\""), "{text}");

    assert_eq!(game.stop().unwrap(), Outcome::Stopped);
    assert!(!record_file(&s.0).exists());
    assert_eq!(running(&s.0).unwrap(), None);
}

#[test]
fn a_game_that_quits_on_its_own_removes_its_record() {
    let s = scratch("quits");
    let game = start(&s.0, "/bin/sleep", &["0.2"]);
    assert!(record_file(&s.0).exists());
    assert_eq!(game.wait(&AtomicBool::new(false)).unwrap(), Outcome::Quit);
    assert!(!record_file(&s.0).exists());
}

#[test]
fn a_launch_while_a_game_runs_is_refused_naming_its_profile() {
    let s = scratch("refused");
    let game = sleeping(&s.0);
    let before = fs::read(record_file(&s.0)).unwrap();
    let error = claim(&s.0).err().expect("a second claim was given");
    assert!(
        matches!(&error, LaunchError::Playing { profile } if profile == PROFILE),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "a game is running for the profile \"p2\"; \"bmac stop\" stops it"
    );
    assert_eq!(fs::read(record_file(&s.0)).unwrap(), before);
    assert!(alive(game.pid()));
    game.stop().unwrap();
    assert!(claim(&s.0).is_ok());
}

#[test]
fn a_record_whose_pid_is_gone_is_stale_and_removed() {
    let s = scratch("gone");
    let mut other = Other::start();
    let pid = other.pid();
    write_record_for(&s.0, pid);
    other.0.kill().unwrap();
    other.0.wait().unwrap();
    assert_eq!(running(&s.0).unwrap(), None);
    assert!(!record_file(&s.0).exists());
    assert!(claim(&s.0).is_ok());
}

#[test]
fn a_reused_pid_running_another_program_is_stale_and_never_signalled() {
    let s = scratch("reused");
    let mut other = Other::start();
    write_record_for(&s.0, other.pid());
    assert_eq!(stop_running(&s.0).unwrap(), None);
    assert!(!record_file(&s.0).exists());
    thread::sleep(Duration::from_millis(100));
    assert!(
        other.still_running(),
        "a process that is not the game ended"
    );
    write_record_for(&s.0, other.pid());
    assert!(claim(&s.0).is_ok());
    assert!(other.still_running());
}

#[test]
fn a_reused_pid_with_another_start_time_is_stale_and_never_signalled() {
    let s = scratch("restarted");
    let game = sleeping(&s.0);
    let mut stale = record(&s.0);
    stale.started = "Thu Jan  1 00:00:00 1970".into();
    write_atomic(&s.0, RUNNING_FILE, &stale).unwrap();
    assert_eq!(stop_running(&s.0).unwrap(), None);
    assert!(!record_file(&s.0).exists());
    assert!(
        alive(game.pid()),
        "the game was signalled for a stale record"
    );
    game.stop().unwrap();
}

#[test]
fn a_zombie_is_not_a_running_game() {
    let s = scratch("zombie");
    let game = start(&s.0, "/bin/sleep", &["0.1"]);
    thread::sleep(Duration::from_millis(500));
    assert!(alive(game.pid()), "the zombie was reaped");
    assert_eq!(running(&s.0).unwrap(), None);
    assert_eq!(game.wait(&AtomicBool::new(false)).unwrap(), Outcome::Quit);
}

#[test]
fn stop_running_asks_the_owner_which_reports_the_game_stopped() {
    let s = scratch("asks-owner");
    let game = sleeping(&s.0);
    let recorded = record(&s.0);
    thread::scope(|scope| {
        let waiter = scope.spawn(|| game.wait(&AtomicBool::new(false)));
        let stopped = stop_running_with(&s.0, GRACE, STOP_SLACK).unwrap();
        assert_eq!(stopped, Some(recorded));
        assert_eq!(waiter.join().unwrap().unwrap(), Outcome::Stopped);
    });
    assert!(!record_file(&s.0).exists());
    assert!(!s.0.join(STOP_FILE).exists());
    assert!(!alive(game.pid()));
}

#[test]
fn a_stop_request_for_another_game_is_ignored() {
    let s = scratch("other-request");
    let game = sleeping(&s.0);
    let request = StopRequest {
        pid: game.pid(),
        started: "Thu Jan  1 00:00:00 1970".into(),
    };
    write_atomic(&s.0, STOP_FILE, &request).unwrap();
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let waiter = scope.spawn(|| game.wait(&stop));
        thread::sleep(OWNER_POLL * 10);
        assert!(
            alive(game.pid()),
            "a request for another game stopped this one"
        );
        stop.store(true, Ordering::SeqCst);
        assert_eq!(waiter.join().unwrap().unwrap(), Outcome::Stopped);
    });
}

/// The record of `data`'s game, rewritten so its owner reads as gone.
fn orphan(data: &Path) {
    let mut record = record(data);
    record.owner_started = "Thu Jan  1 00:00:00 1970".into();
    write_atomic(data, RUNNING_FILE, &record).unwrap();
}

#[test]
fn with_its_owner_gone_stop_running_sends_sigterm_to_the_game_itself() {
    let s = scratch("orphan-term");
    let game = sleeping(&s.0);
    orphan(&s.0);
    let begun = Instant::now();
    assert!(
        stop_running_with(&s.0, GRACE, STOP_SLACK)
            .unwrap()
            .is_some()
    );
    assert!(begun.elapsed() < GRACE, "{:?}", begun.elapsed());
    assert!(!record_file(&s.0).exists());
    assert_eq!(
        game.wait(&AtomicBool::new(false)).unwrap(),
        Outcome::Crashed(super::super::Crash::Signal(15))
    );
}

#[test]
fn with_its_owner_gone_a_game_that_ignores_sigterm_is_killed_after_the_grace_period() {
    let s = scratch("orphan-kill");
    let game = start(
        &s.0,
        "/bin/sh",
        &["-c", "trap '' TERM; while :; do sleep 0.05; done"],
    );
    orphan(&s.0);
    let begun = Instant::now();
    assert!(
        stop_running_with(&s.0, GRACE, STOP_SLACK)
            .unwrap()
            .is_some()
    );
    assert!(begun.elapsed() >= GRACE, "{:?}", begun.elapsed());
    assert_eq!(
        game.wait(&AtomicBool::new(false)).unwrap(),
        Outcome::Crashed(super::super::Crash::Signal(9))
    );
}

#[test]
fn a_linked_record_is_refused_and_its_target_never_touched() {
    let s = scratch("linked-record");
    let target = s.0.join("elsewhere.json");
    fs::write(&target, b"{}").unwrap();
    symlink(&target, record_file(&s.0)).unwrap();
    for error in [running(&s.0).unwrap_err(), claim(&s.0).err().unwrap()] {
        assert!(
            matches!(&error, LaunchError::LinkedRunningRecord(path) if *path == record_file(&s.0)),
            "{error:?}"
        );
    }
    assert_eq!(fs::read(&target).unwrap(), b"{}");
    assert!(
        fs::symlink_metadata(record_file(&s.0))
            .unwrap()
            .is_symlink()
    );
}

fn remove(path: &Path) {
    fs::remove_file(path).unwrap();
}

#[test]
fn a_record_removed_while_it_is_read_is_no_running_game() {
    let s = scratch("removed-record");
    let game = sleeping(&s.0);
    let recorded = record(&s.0);
    let restore = || write_atomic(&s.0, RUNNING_FILE, &recorded).unwrap();

    let found = acting_before_open(remove, || running(&s.0));
    assert_eq!(found.unwrap(), None);
    restore();
    let found = acting_before_open(remove, || running_now(&s.0));
    assert_eq!(found.unwrap(), None);
    restore();
    let stopped = acting_before_open(remove, || stop_running(&s.0));
    assert_eq!(stopped.unwrap(), None);

    restore();
    assert_eq!(running(&s.0).unwrap(), Some(recorded));
    game.stop().unwrap();
}

#[test]
fn a_stop_request_removed_while_it_is_read_is_no_request() {
    let s = scratch("removed-request");
    let request = StopRequest {
        pid: std::process::id(),
        started: String::new(),
    };
    write_atomic(&s.0, STOP_FILE, &request).unwrap();
    let read = || read_json::<StopRequest>(&s.0, STOP_FILE);
    assert_eq!(read().unwrap(), Some(request));
    assert_eq!(acting_before_open(remove, read).unwrap(), None);
}

/// The stop's first look finds the game. Its second, after the request, is held until the owner has removed the
/// record.
#[test]
fn a_stop_whose_look_meets_the_owner_removing_the_record_succeeds() {
    let s = scratch("stop-meets-clear");
    let game = sleeping(&s.0);
    let recorded = record(&s.0);
    let mut looks = 0;
    let until_removed = move |path: &Path| {
        looks += 1;
        let deadline = Instant::now() + Duration::from_secs(30);
        while looks == 2 && path.exists() {
            assert!(Instant::now() < deadline, "the owner kept the record");
            thread::sleep(Duration::from_millis(5));
        }
    };
    thread::scope(|scope| {
        let waiter = scope.spawn(|| game.wait(&AtomicBool::new(false)));
        let stopped =
            acting_before_open(until_removed, || stop_running_with(&s.0, GRACE, STOP_SLACK));
        assert_eq!(waiter.join().unwrap().unwrap(), Outcome::Stopped);
        assert_eq!(stopped.unwrap(), Some(recorded));
    });
}

#[test]
fn a_record_replaced_while_it_is_read_is_still_a_running_game() {
    let s = scratch("replaced-record");
    let game = sleeping(&s.0);
    let live = record(&s.0);
    let stale = RunningGame {
        started: "Thu Jan  1 00:00:00 1970".into(),
        ..live.clone()
    };
    let replacing = || {
        write_atomic(&s.0, RUNNING_FILE, &stale).unwrap();
        let (data, live) = (s.0.clone(), live.clone());
        move |_: &Path| write_atomic(&data, RUNNING_FILE, &live).unwrap()
    };
    let found = acting_before_open(replacing(), || running(&s.0));
    assert_eq!(found.unwrap(), Some(live.clone()));
    let found = acting_before_open(replacing(), || running_now(&s.0));
    assert_eq!(found.unwrap(), Some(live.clone()));
    let refused = acting_before_open(replacing(), || claim(&s.0).err());
    assert!(
        matches!(&refused, Some(LaunchError::Playing { profile }) if profile == PROFILE),
        "{refused:?}"
    );
    game.stop().unwrap();
}

/// Why `file` is refused, with `act` run on it just before it is opened.
fn read_after(data: &Path, file: &str, act: impl FnMut(&Path) + 'static) -> LaunchError {
    acting_before_open(act, || {
        if file == RUNNING_FILE {
            running(data).map(|_| ())
        } else {
            read_json::<StopRequest>(data, file).map(|_| ())
        }
    })
    .unwrap_err()
}

#[test]
fn a_record_or_request_that_turns_into_something_unreadable_is_refused() {
    let s = scratch("swapped");
    let other = Other::start();
    let target = s.0.join("elsewhere.json");
    for name in [RUNNING_FILE, STOP_FILE] {
        let path = s.0.join(name);
        let restore = || {
            write_record_for(&s.0, other.pid());
            let request = StopRequest {
                pid: other.pid(),
                started: String::new(),
            };
            write_atomic(&s.0, STOP_FILE, &request).unwrap();
        };
        restore();
        fs::copy(&path, &target).unwrap();
        for to in [target.clone(), s.0.join("missing.json")] {
            restore();
            let error = read_after(&s.0, name, move |path| {
                remove(path);
                symlink(&to, path).unwrap();
            });
            assert!(
                matches!(&error, LaunchError::LinkedRunningRecord(linked) if *linked == path),
                "{error:?}"
            );
        }

        restore();
        let error = read_after(&s.0, name, |path| {
            fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        });
        assert!(
            matches!(&error, LaunchError::BadRunningRecord { path: bad, reason }
                if *bad == path && reason.contains("Permission denied")),
            "{error:?}"
        );

        restore();
        let error = read_after(&s.0, name, |path| {
            remove(path);
            fs::create_dir(path).unwrap();
        });
        assert!(
            matches!(&error, LaunchError::BadRunningRecord { path: bad, .. } if *bad == path),
            "{error:?}"
        );
        fs::remove_dir(&path).unwrap();
    }
}

#[test]
fn a_linked_data_folder_or_lock_is_refused() {
    let s = scratch("linked-folder");
    let real = s.0.join("real");
    fs::create_dir(&real).unwrap();
    let linked = s.0.join("linked");
    symlink(&real, &linked).unwrap();
    let error = claim(&linked).err().unwrap();
    assert!(
        matches!(&error, LaunchError::LinkedRunningRecord(path) if *path == linked),
        "{error:?}"
    );

    let data = s.0.join("data");
    fs::create_dir(&data).unwrap();
    let target = s.0.join("lock-target");
    symlink(&target, data.join(LOCK_FILE)).unwrap();
    let error = claim(&data).err().unwrap();
    assert!(
        matches!(&error, LaunchError::LinkedRunningRecord(path) if *path == data.join(LOCK_FILE)),
        "{error:?}"
    );
    assert!(!target.exists());
}

#[test]
fn the_record_is_written_to_a_temp_file_renamed_into_place() {
    let s = scratch("atomic");
    let mut other = Other::start();
    write_record_for(&s.0, other.pid());
    other.0.kill().unwrap();
    other.0.wait().unwrap();
    let before = fs::read(record_file(&s.0)).unwrap();
    // A second name for the stale record: an in-place write would change it, a rename leaves it as it was.
    let old = s.0.join("old-link");
    fs::hard_link(record_file(&s.0), &old).unwrap();
    let game = start(&s.0, "/bin/sleep", &["30"]);
    assert_eq!(fs::read(&old).unwrap(), before);
    assert_eq!(record(&s.0).pid(), game.pid());
    let mut left: Vec<String> = fs::read_dir(&s.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    left.sort();
    assert!(left.is_empty(), "{left:?}");
    game.stop().unwrap();
}

#[test]
fn a_record_that_cannot_be_read_is_an_error_and_left_in_place() {
    let s = scratch("bad");
    for text in ["not json", "{\"schema\":1}"] {
        fs::write(record_file(&s.0), text).unwrap();
        let error = claim(&s.0).err().unwrap();
        assert!(
            matches!(error, LaunchError::BadRunningRecord { .. }),
            "{error:?}"
        );
        assert!(
            error
                .to_string()
                .contains("delete it once no game is running")
        );
        assert_eq!(fs::read_to_string(record_file(&s.0)).unwrap(), text);
    }
    let mut other = Other::start();
    let mut newer = write_record_for(&s.0, other.pid());
    newer.schema = 2;
    write_atomic(&s.0, RUNNING_FILE, &newer).unwrap();
    let error = running(&s.0).unwrap_err();
    assert!(error.to_string().contains("schema 2 is not 1"), "{error}");
    assert!(other.still_running());
}

#[test]
fn ps_reads_a_processs_start_time_and_executable_path() {
    let s = scratch("ps");
    // Every kind of byte ps encodes: tab, backslash, DEL, a meta control byte, UTF-8, space and a control byte.
    let name = b"a\tb\\c\x7fd\xc2\x85e\xc3\xa9f g\x01h";
    let link = s.0.join(std::ffi::OsStr::from_bytes(name));
    symlink("/bin/sleep", &link).unwrap();
    let mut child = Command::new(&link).arg("30").spawn().unwrap();
    let found = probe(child.id()).unwrap().expect("no process");
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(
        String::from_utf8_lossy(&found.executable),
        String::from_utf8_lossy(&ps_text(link.as_os_str().as_encoded_bytes()))
    );
    assert_eq!(found.started.split(' ').count(), LSTART_TOKENS);
    assert_eq!(probe(child.id()).unwrap(), None);
    assert_eq!(probe(0).unwrap(), None);
    assert_eq!(probe(1).unwrap(), None);
    assert_eq!(probe(u32::MAX).unwrap(), None);
}

#[test]
fn ps_output_is_split_into_start_time_and_executable() {
    assert_eq!(
        parse_ps(b"Sat Dec  5 09:01:02 2026     /data dir/bmac.app/Contents/MacOS/bmac\n"),
        Some(Process {
            started: "Sat Dec 5 09:01:02 2026".into(),
            executable: b"/data dir/bmac.app/Contents/MacOS/bmac".to_vec(),
        })
    );
    assert_eq!(parse_ps(b"Sat Dec 19 10:49:42 2026\n"), None);
    assert_eq!(parse_ps(b"garbage\n"), None);
    assert_eq!(parse_ps(b""), None);
}

#[test]
fn ps_text_encodes_as_ps_does() {
    assert_eq!(ps_text(b"/a b/c"), b"/a b/c");
    assert_eq!(ps_text(b"\t\n"), b"\\011\\012");
    assert_eq!(ps_text(b"\x01\x7f\\"), b"^A^?\\");
    assert_eq!(ps_text(b"\xc3\xa9\x85\xff"), b"M-CM-)M^EM^?");
}

#[test]
fn the_lock_is_not_inherited_by_the_game() {
    let s = scratch("cloexec");
    let game = sleeping(&s.0);
    let mode = fs::metadata(s.0.join(LOCK_FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    // The claim's lock was dropped after the start; a game holding it would block this.
    let (sender, receiver) = std::sync::mpsc::channel();
    let data = s.0.clone();
    thread::spawn(move || sender.send(Lock::take(&data).is_ok()));
    assert_eq!(receiver.recv_timeout(Duration::from_secs(5)), Ok(true));
    game.stop().unwrap();
}

/// A stand-in `ps` that runs `body`, named `name`.
fn fake_ps(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// [`probe_with`], tried again while the script is busy: a fork in another test thread can hold the file open
/// for writing just after it was written.
fn probe_fake(ps: &Path) -> io::Result<Option<Process>> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match probe_with(ps, std::process::id()) {
            Err(error)
                if error.kind() == io::ErrorKind::ExecutableFileBusy
                    && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            result => return result,
        }
    }
}

#[test]
fn only_a_quiet_exit_1_from_ps_reads_as_a_process_that_is_gone() {
    let s = scratch("ps-fails");
    let line = "echo 'Sat Dec 19 10:49:42 2026 /x'\n";
    let gone = fake_ps(&s.0, "gone", "exit 1\n");
    let found = fake_ps(&s.0, "found", line);
    let failing = [
        fake_ps(&s.0, "says-why", "echo 'ps: something broke' >&2\nexit 1\n"),
        fake_ps(&s.0, "exit-2", "exit 2\n"),
        fake_ps(&s.0, "warns", &format!("{line}echo warning >&2\n")),
    ];
    assert_eq!(probe_fake(&gone).unwrap(), None);
    assert!(probe_fake(&found).unwrap().is_some());
    for ps in failing {
        let error = probe_fake(&ps).unwrap_err();
        assert!(
            error.to_string().contains("ps failed"),
            "{}: {error}",
            ps.display()
        );
    }
    assert!(probe_fake(&s.0.join("missing")).is_err());
}

#[test]
fn a_ps_ended_by_ctrl_c_is_asked_again_and_its_next_answer_counts() {
    let s = scratch("ps-again");
    let first = "[ -e \"$0.asked\" ] || { touch \"$0.asked\"; kill -INT $$; }\n";
    let line = "echo 'Sat Dec 19 10:49:42 2026 /x'\n";
    let found = fake_ps(&s.0, "found", &format!("{first}{line}"));
    let gone = fake_ps(&s.0, "gone", &format!("{first}exit 1\n"));
    let failing = fake_ps(&s.0, "failing", &format!("{first}exit 2\n"));
    assert_eq!(probe_fake(&found).unwrap().unwrap().executable, b"/x");
    assert_eq!(probe_fake(&gone).unwrap(), None);
    let error = probe_fake(&failing).unwrap_err();
    assert!(error.to_string().contains("exit status: 2"), "{error}");
}

#[test]
fn a_ps_that_every_try_ends_by_sigint_is_an_error_after_the_last() {
    let s = scratch("ps-never");
    let count = "echo asked >> \"$0.asked\"\n";
    let asked = |ps: &Path| {
        let text = fs::read_to_string(format!("{}.asked", ps.display())).unwrap();
        text.lines().count()
    };
    let interrupted = fake_ps(&s.0, "interrupted", &format!("{count}kill -INT $$\n"));
    let error = probe_fake(&interrupted).unwrap_err();
    assert!(error.to_string().contains("SIGINT"), "{error}");
    assert_eq!(asked(&interrupted), PS_TRIES);
    // Any other end is an answer about ps, not about a Ctrl+C.
    let killed = fake_ps(&s.0, "killed", &format!("{count}kill -KILL $$\n"));
    assert!(probe_fake(&killed).is_err());
    assert_eq!(asked(&killed), 1);
}

/// A `ps` that makes `ready`, then answers once `release` exists. A SIGINT ends it as one ends `/bin/ps`; the trap
/// makes that so even when it arrives between two sleeps. A second one fails, so asking again cannot hide a `ps` that
/// got the signal. It gives up after a minute or more, so a failed test
/// leaves nothing running.
const WAITING_PS: &str = "cd \"$(dirname \"$0\")\" || exit 2\n\
     trap 'trap - INT; kill -INT $$' INT\n\
     mkdir ready || exit 2\n\
     i=0\n\
     while [ ! -e release ]; do\n\
     i=$((i+1)); [ $i -gt 1200 ] && exit 3\n\
     sleep 0.05\n\
     done\n\
     echo 'Sat Dec 19 10:49:42 2026 /x'\n";

/// The terminal sends Ctrl+C to every process in bmac's group. This test binary, run again as the leader of a group
/// of its own, takes bmac's place, so the SIGINT reaches neither the other tests nor cargo.
#[test]
fn a_ctrl_c_while_ps_runs_does_not_fail_the_check() {
    const CHILD: &str = "BMAC_CTRL_C_TEST_CHILD";
    if let Some(ps) = std::env::var_os(CHILD) {
        // Caught, as `bmac launch` does. An ignored SIGINT would stay ignored in ps.
        let caught = Arc::new(AtomicBool::new(false));
        signal_hook::flag::register(signal_hook::consts::SIGINT, caught).unwrap();
        let found = probe_fake(Path::new(&ps)).unwrap();
        assert_eq!(found.expect("no process").executable, b"/x");
        return;
    }
    let s = scratch("ctrl-c");
    let ps = fake_ps(&s.0, "ps", WAITING_PS);
    let mut checker = Other(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "launch::running::tests::a_ctrl_c_while_ps_runs_does_not_fail_the_check",
                "--nocapture",
            ])
            .env(CHILD, &ps)
            .process_group(0)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    while !s.0.join("ready").exists() {
        assert!(checker.still_running(), "the check ended before ps started");
        assert!(Instant::now() < deadline, "ps never started");
        thread::sleep(Duration::from_millis(10));
    }
    let group = Pid::from_raw(checker.pid() as i32).unwrap();
    kill_process_group(group, Signal::INT).unwrap();
    fs::write(s.0.join("release"), b"").unwrap();

    let stdout = io::read_to_string(checker.0.stdout.take().unwrap()).unwrap();
    let stderr = io::read_to_string(checker.0.stderr.take().unwrap()).unwrap();
    let status = checker.0.wait().unwrap();
    assert!(status.success(), "{status}: {stdout}{stderr}");
    assert!(
        stdout.contains("1 passed"),
        "the child ran no test: {stdout}"
    );
}

/// How a game that `signal` ends before any stop reads to a wait whose stop flag is `stop`.
fn ended_by(data: &Path, signal: &str, stop: bool) -> Outcome {
    let game = start(data, "/bin/sh", &["-c", &format!("kill -{signal} $$")]);
    let deadline = Instant::now() + Duration::from_secs(30);
    while probe(game.pid()).unwrap().unwrap().executable != b"<defunct>" {
        assert!(Instant::now() < deadline, "the game did not end");
        thread::sleep(Duration::from_millis(10));
    }
    game.wait(&AtomicBool::new(stop)).unwrap()
}

#[test]
fn a_game_ended_by_the_ctrl_c_that_stops_it_reads_as_stopped() {
    let s = scratch("game-ctrl-c");
    let crashed = |signal: Signal| Outcome::Crashed(Crash::Signal(signal.as_raw()));
    assert_eq!(ended_by(&s.0, "INT", true), Outcome::Stopped);
    // A SIGINT nobody asked bmac to stop for, and any other signal, is still a crash.
    assert_eq!(ended_by(&s.0, "INT", false), crashed(Signal::INT));
    assert_eq!(ended_by(&s.0, "KILL", true), crashed(Signal::KILL));
}

#[test]
fn a_claim_that_must_wait_says_so_once_then_takes_the_lock() {
    let s = scratch("waits");
    let held = Lock::take(&s.0).unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let data = s.0.clone();
    let claimer =
        thread::spawn(move || claim_waiting(&data, || sender.send(()).unwrap()).map(|_| ()));
    assert_eq!(receiver.recv_timeout(Duration::from_secs(5)), Ok(()));
    thread::sleep(Duration::from_millis(100));
    assert!(
        !claimer.is_finished(),
        "the claim did not wait for the lock"
    );
    drop(held);
    assert!(claimer.join().unwrap().is_ok());

    // Another test thread's fork holds a copy of the lock's descriptor until its exec closes it, so a free lock
    // can read as held for that moment; it must read as free once such a window has passed.
    let free = (0..50).any(|_| {
        let mut said = false;
        claim_waiting(&s.0, || said = true).unwrap();
        if said {
            thread::sleep(Duration::from_millis(20));
        }
        !said
    });
    assert!(free, "a free lock was reported as held");
}
