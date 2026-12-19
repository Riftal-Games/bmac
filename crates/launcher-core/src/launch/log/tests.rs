use std::fs;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, UNIX_EPOCH};

use super::*;
use crate::launch::game::Game;

/// A follow over `bytes` that are all already written, and the lines it hands on.
fn lines_of(bytes: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    follow(Cursor::new(bytes), &AtomicBool::new(true), |line| {
        lines.push(line.to_owned())
    })
    .unwrap();
    lines
}

/// Removes a test's scratch folder when the test ends, passed or failed.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(test: &str) -> Scratch {
    let dir = std::env::temp_dir()
        .join(format!("bmac-log-{}", std::process::id()))
        .join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

/// A stand-in client, a `/bin/sh` script with `body`, whose output goes to a new log in `dir`.
fn start_logged(dir: &Path, body: &str) -> (Game, GameLog) {
    let script = dir.join("client");
    fs::write(&script, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let log = GameLog::create(&dir.join("logs"), "p2", SystemTime::now()).unwrap();
    let mut command = Command::new(script);
    log.attach(&mut command).unwrap();
    (
        Game::start(command, Duration::from_millis(500)).unwrap(),
        log,
    )
}

/// Runs a stand-in to its end while following its log, and returns the lines the callback got.
fn followed_lines(test: &str, body: &str) -> Vec<String> {
    let s = scratch(test);
    let (game, log) = start_logged(&s.0, body);
    let mut lines = Vec::new();
    game.wait_following(&AtomicBool::new(false), log.reader().unwrap(), |line| {
        lines.push(line.to_owned())
    })
    .unwrap();
    lines
}

#[test]
fn the_stamp_is_the_utc_date_and_time() {
    assert_eq!(utc_stamp(at(0)), "19700101T000000Z");
    assert_eq!(utc_stamp(at(951_868_800)), "20000301T000000Z");
    assert_eq!(utc_stamp(at(1_709_251_199)), "20240229T235959Z");
    assert_eq!(utc_stamp(at(1_766_102_400)), "20251219T000000Z");
    assert_eq!(
        utc_stamp(UNIX_EPOCH - Duration::from_secs(5)),
        "19700101T000000Z"
    );
}

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn log_name(secs: u64) -> String {
    format!("{}.log", utc_stamp(at(secs)))
}

#[test]
fn a_log_is_named_by_its_utc_stamp_and_only_the_user_can_read_it() {
    let s = scratch("name");
    let log = GameLog::create(&s.0.join("logs"), "p2", at(1_766_102_400)).unwrap();
    assert_eq!(log.path(), s.0.join("logs/p2/20251219T000000Z.log"));
    let mode = fs::metadata(log.path()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn launches_in_the_same_second_get_their_own_logs_that_still_sort_by_time() {
    let s = scratch("same-second");
    let created: Vec<_> = (0..12)
        .map(|_| {
            let log = GameLog::create(&s.0, "p2", at(0)).unwrap();
            log.path().file_name().unwrap().to_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(created[0], "19700101T000000Z.log");
    assert_eq!(created[1], "19700101T000000Z_02.log");
    assert_eq!(created[9], "19700101T000000Z_10.log");
    assert_eq!(created[11], "19700101T000000Z_12.log");
    let mut sorted = created.clone();
    sorted.sort();
    assert_eq!(sorted, created);
    assert_eq!(names(&s.0.join("p2")), created[2..]);
}

#[test]
fn the_newest_ten_logs_are_kept_and_other_files_are_left_alone() {
    let s = scratch("prune");
    for second in 0..12 {
        GameLog::create(&s.0, "p2", at(second)).unwrap();
    }
    let dir = s.0.join("p2");
    fs::write(dir.join("notes.txt"), b"").unwrap();
    fs::write(dir.join("mine.log"), b"").unwrap();
    GameLog::create(&s.0, "p2", at(100)).unwrap();
    let mut expected: Vec<_> = (3..12).map(log_name).collect();
    expected.push(log_name(100));
    expected.extend(["mine.log".to_owned(), "notes.txt".to_owned()]);
    expected.sort();
    assert_eq!(names(&dir), expected);
}

#[test]
fn the_log_just_created_is_kept_when_ten_others_are_stamped_later() {
    let s = scratch("future");
    let dir = s.0.join("p2");
    fs::create_dir_all(&dir).unwrap();
    let future = 4_102_444_800;
    for second in 0..10 {
        fs::write(dir.join(log_name(future + second)), b"").unwrap();
    }
    let log = GameLog::create(&s.0, "p2", at(1_766_102_400)).unwrap();
    assert!(log.path().is_file(), "the new log was deleted");
    let mut expected: Vec<_> = (1..10).map(|second| log_name(future + second)).collect();
    expected.push(log_name(1_766_102_400));
    expected.sort();
    assert_eq!(names(&dir), expected);
}

#[test]
fn a_link_named_like_a_log_is_neither_counted_nor_deleted() {
    let s = scratch("link-in-folder");
    let dir = s.0.join("p2");
    fs::create_dir_all(&dir).unwrap();
    let target = s.0.join("keep-me");
    fs::write(&target, b"mine").unwrap();
    let link = log_name(0);
    std::os::unix::fs::symlink(&target, dir.join(&link)).unwrap();
    for second in 1..=12 {
        GameLog::create(&s.0, "p2", at(second)).unwrap();
    }
    let mut expected: Vec<_> = (3..=12).map(log_name).collect();
    expected.push(link.clone());
    expected.sort();
    assert_eq!(names(&dir), expected);
    assert!(fs::symlink_metadata(dir.join(&link)).unwrap().is_symlink());
    assert_eq!(fs::read(&target).unwrap(), b"mine");
}

#[test]
fn a_linked_logs_or_profile_folder_is_refused_and_nothing_is_written_through_it() {
    for linked in ["logs", "logs/p2"] {
        let s = scratch(&format!("linked-{}", linked.replace('/', "-")));
        let elsewhere = s.0.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        let link = s.0.join(linked);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
        let error = GameLog::create(&s.0.join("logs"), "p2", at(0)).unwrap_err();
        assert!(
            matches!(&error, LaunchError::LinkedLogFolder(path) if *path == link),
            "{linked}: {error}"
        );
        assert!(names(&elsewhere).is_empty(), "{linked}");
    }
}

#[test]
fn only_names_bmac_gives_count_as_logs() {
    for name in ["20251219T000000Z.log", "20251219T000000Z_12.log"] {
        assert!(is_log_name(name), "{name}");
    }
    for name in [
        "mine.log",
        "20251219T000000Z",
        "20251219T000000Z.txt",
        "20251219T000000Z_.log",
        "20251219T000000Z_2.log",
        "20251219T000000Z_123.log",
        "20251219T000000Z-02.log",
        "2025121900000000.log",
        "20251219T000000Zx.log",
    ] {
        assert!(!is_log_name(name), "{name}");
    }
}

#[test]
fn a_log_folder_that_is_a_file_is_an_error() {
    let s = scratch("not-a-folder");
    let logs = s.0.join("logs");
    fs::write(&logs, b"").unwrap();
    let error = GameLog::create(&logs, "p2", at(0)).unwrap_err().to_string();
    assert!(
        error.starts_with(&format!("could not write {}", logs.display())),
        "{error}"
    );
}

#[test]
fn stdout_and_stderr_land_in_the_log_in_the_order_they_were_written() {
    let s = scratch("both");
    let (game, log) = start_logged(&s.0, "echo one\necho two >&2\necho three\n");
    game.wait(&AtomicBool::new(false)).unwrap();
    assert_eq!(fs::read_to_string(log.path()).unwrap(), "one\ntwo\nthree\n");
}

#[test]
fn a_client_whose_handle_and_follow_are_gone_keeps_writing_its_log() {
    let s = scratch("outlives");
    let done = s.0.join("done");
    let (game, log) = start_logged(
        &s.0,
        &format!(
            "sleep 0.3\ni=0\nwhile [ $i -lt 2000 ]; do echo \"line $i\"; i=$((i+1)); done\ntouch {}\n",
            done.display()
        ),
    );
    let path = log.path().to_path_buf();
    drop(log);
    drop(game);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done.exists() {
        assert!(Instant::now() < deadline, "the client did not finish");
        thread::sleep(Duration::from_millis(20));
    }
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text.lines().count(), 2000);
    assert_eq!(text.lines().last(), Some("line 1999"));
}

#[test]
fn lines_from_a_stand_in_reach_the_callback_in_order() {
    let lines = followed_lines(
        "order",
        "i=0\nwhile [ $i -lt 500 ]; do echo \"line $i\"; i=$((i+1)); done\n",
    );
    let expected: Vec<_> = (0..500).map(|i| format!("line {i}")).collect();
    assert_eq!(lines, expected);
}

#[test]
fn a_partial_line_waits_for_its_newline() {
    let lines = followed_lines(
        "partial",
        "printf 'par'\nsleep 0.35\nprintf 'tial\\r\\n'\nsleep 0.25\necho next\n",
    );
    assert_eq!(lines, ["partial", "next"]);
}

#[test]
fn the_last_line_without_a_newline_is_handed_on_at_exit() {
    let lines = followed_lines("last", "echo first\nprintf 'end'\n");
    assert_eq!(lines, ["first", "end"]);
}

#[test]
fn bytes_that_are_not_utf8_do_not_stop_the_follow() {
    let lines = followed_lines("not-utf8", "printf 'a\\377b\\n'\necho after\n");
    assert_eq!(lines, ["a\u{FFFD}b", "after"]);
}

#[test]
fn an_empty_log_hands_on_nothing() {
    let mut lines = Vec::new();
    follow(Cursor::new(Vec::new()), &AtomicBool::new(true), |line| {
        lines.push(line.to_owned())
    })
    .unwrap();
    assert!(lines.is_empty());
}

#[test]
fn a_read_error_ends_the_follow_with_that_error() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("disk gone"))
        }
    }
    let error = follow(Broken, &AtomicBool::new(false), |_| {}).unwrap_err();
    assert_eq!(error.to_string(), "disk gone");
}

#[test]
fn a_stop_during_a_follow_still_hands_on_every_line() {
    let s = scratch("stopped");
    let ready = s.0.join("ready");
    let (game, log) = start_logged(
        &s.0,
        &format!(
            "trap 'echo bye; exit 0' TERM\necho hello\ntouch {}\nwhile :; do sleep 0.05; done\n",
            ready.display()
        ),
    );
    let stop = AtomicBool::new(false);
    let mut lines = Vec::new();
    thread::scope(|scope| {
        scope.spawn(|| {
            while !ready.exists() {
                thread::sleep(Duration::from_millis(10));
            }
            stop.store(true, Ordering::SeqCst);
        });
        let outcome = game
            .wait_following(&stop, log.reader().unwrap(), |line| {
                lines.push(line.to_owned())
            })
            .unwrap();
        assert_eq!(outcome, crate::launch::Outcome::Stopped);
    });
    // The group's SIGTERM also ends the stand-in's `sleep`, and `sh` may report that on stderr in between.
    assert_eq!(
        lines.first().map(String::as_str),
        Some("hello"),
        "{lines:?}"
    );
    assert_eq!(lines.last().map(String::as_str), Some("bye"), "{lines:?}");
}

#[test]
fn a_line_longer_than_the_cap_is_handed_on_in_pieces_of_the_cap() {
    let mut bytes = vec![b'a'; 3 * MAX_LINE + 100];
    bytes.extend_from_slice(b"\nnext\n");
    let lines = lines_of(&bytes);
    let lengths: Vec<_> = lines.iter().map(String::len).collect();
    assert_eq!(lengths, [MAX_LINE, MAX_LINE, MAX_LINE, 100, 4]);
    assert!(
        lines[..4]
            .iter()
            .all(|line| line.bytes().all(|b| b == b'a'))
    );
    assert_eq!(lines[4], "next");
}

#[test]
fn a_line_of_exactly_the_cap_is_one_line() {
    let mut bytes = vec![b'a'; MAX_LINE];
    bytes.extend_from_slice(b"\nnext");
    let lengths: Vec<_> = lines_of(&bytes).iter().map(String::len).collect();
    assert_eq!(lengths, [MAX_LINE, 4]);
}

#[test]
fn a_long_last_line_without_a_newline_is_handed_on_in_pieces_at_exit() {
    let bytes = vec![b'a'; MAX_LINE + 10];
    let lengths: Vec<_> = lines_of(&bytes).iter().map(String::len).collect();
    assert_eq!(lengths, [MAX_LINE, 10]);
}

#[test]
fn a_line_that_arrives_a_byte_at_a_time_is_one_line() {
    struct ByteAtATime(Cursor<Vec<u8>>);
    impl Read for ByteAtATime {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let len = buf.len().min(1);
            self.0.read(&mut buf[..len])
        }
    }
    let mut lines = Vec::new();
    let log = ByteAtATime(Cursor::new(b"one\ntwo\nthree".to_vec()));
    follow(log, &AtomicBool::new(true), |line| {
        lines.push(line.to_owned())
    })
    .unwrap();
    assert_eq!(lines, ["one", "two", "three"]);
}

#[test]
fn a_hundredth_launch_in_one_second_is_refused() {
    let s = scratch("full-second");
    let dir = s.0.join("p2");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("19700101T000000Z_99.log"), b"").unwrap();
    let error = GameLog::create(&s.0, "p2", at(0)).unwrap_err().to_string();
    assert!(
        error.starts_with(&format!("could not write {}", dir.display())),
        "{error}"
    );
    assert_eq!(names(&dir), ["19700101T000000Z_99.log"]);
}
