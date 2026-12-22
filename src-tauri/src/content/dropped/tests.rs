use std::path::PathBuf;
use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};

use launcher_core::google::signin::WINDOW_LABEL;
use tauri::{DragDropEvent, PhysicalPosition, WindowEvent};

use super::{Dropped, KEPT_FOR};
use crate::ipc::MAIN_WINDOW;

const HILL: &str = "/dropped/hill.mcworld";
const STONE: &str = "/dropped/stone.mcpack";
const MOBS: &str = "/dropped/mobs.mcaddon";

fn paths(paths: &[&str]) -> Vec<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

fn drop_of(files: &[&str]) -> WindowEvent {
    WindowEvent::DragDrop(DragDropEvent::Drop {
        paths: paths(files),
        position: PhysicalPosition::new(1.0, 2.0),
    })
}

/// What a drop of `files` on the main window at `at` leaves.
fn dropped(files: &[&str], at: Instant) -> Dropped {
    let dropped = Dropped::default();
    dropped.record(MAIN_WINDOW, &drop_of(files), at);
    dropped
}

#[test]
fn a_drop_is_taken_once_with_its_files_in_order() {
    let now = Instant::now();
    let last = dropped(&[STONE, HILL], now);
    assert_eq!(last.take(now), Some(paths(&[STONE, HILL])));
    assert_eq!(last.take(now), None);
    last.record(MAIN_WINDOW, &drop_of(&[MOBS]), now);
    assert_eq!(last.take(now), Some(paths(&[MOBS])));
}

#[test]
fn before_any_drop_there_is_nothing_to_take() {
    assert_eq!(Dropped::default().take(Instant::now()), None);
}

#[test]
fn a_drop_replaces_the_earlier_one_and_its_time() {
    let first = Instant::now();
    let last = dropped(&[HILL, STONE], first);
    let second = first + Duration::from_secs(20);
    last.record(MAIN_WINDOW, &drop_of(&[MOBS]), second);
    assert_eq!(last.take(second + KEPT_FOR), Some(paths(&[MOBS])));
}

#[test]
fn a_drop_without_files_leaves_nothing_of_the_earlier_one() {
    let now = Instant::now();
    let last = dropped(&[HILL], now);
    last.record(MAIN_WINDOW, &drop_of(&[]), now);
    assert_eq!(last.take(now), None);
}

#[test]
fn a_drop_is_kept_for_thirty_seconds_and_no_longer() {
    assert_eq!(KEPT_FOR, Duration::from_secs(30));
    let at = Instant::now();
    assert_eq!(
        dropped(&[HILL], at).take(at + KEPT_FOR),
        Some(paths(&[HILL]))
    );
    let late = dropped(&[HILL], at);
    assert_eq!(late.take(at + KEPT_FOR + Duration::from_millis(1)), None);
    assert_eq!(late.take(at), None, "a late call left the files behind");
}

#[test]
fn a_drop_on_another_window_is_ignored_and_replaces_nothing() {
    let now = Instant::now();
    for label in [WINDOW_LABEL, "Main", "other", ""] {
        let last = Dropped::default();
        last.record(label, &drop_of(&[MOBS]), now);
        assert_eq!(last.take(now), None, "{label:?}");

        let last = dropped(&[HILL], now);
        last.record(label, &drop_of(&[MOBS]), now);
        last.record(label, &drop_of(&[]), now);
        assert_eq!(last.take(now), Some(paths(&[HILL])), "{label:?}");
    }
}

#[test]
fn files_dragged_over_the_window_but_not_dropped_are_never_kept() {
    let position = PhysicalPosition::new(1.0, 2.0);
    let events = [
        WindowEvent::DragDrop(DragDropEvent::Enter {
            paths: paths(&[MOBS]),
            position,
        }),
        WindowEvent::DragDrop(DragDropEvent::Over { position }),
        WindowEvent::DragDrop(DragDropEvent::Leave),
        WindowEvent::Focused(true),
    ];
    let now = Instant::now();
    let empty = Dropped::default();
    let last = dropped(&[HILL], now);
    for event in &events {
        empty.record(MAIN_WINDOW, event, now);
        last.record(MAIN_WINDOW, event, now);
    }
    assert_eq!(empty.take(now), None);
    assert_eq!(last.take(now), Some(paths(&[HILL])));
}

#[test]
fn of_calls_that_arrive_together_one_gets_the_files() {
    const CALLS: usize = 8;
    let now = Instant::now();
    for _ in 0..200 {
        let last = dropped(&[HILL], now);
        let start = Barrier::new(CALLS);
        let taken: Vec<_> = thread::scope(|scope| {
            let calls: Vec<_> = (0..CALLS)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        last.take(now)
                    })
                })
                .collect();
            calls
                .into_iter()
                .filter_map(|call| call.join().unwrap())
                .collect()
        });
        assert_eq!(taken, [paths(&[HILL])]);
    }
}
