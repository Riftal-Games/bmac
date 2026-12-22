---
id: T-122
title: Keep Ctrl+C from killing the check on the running game
milestone: M1
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-cli/tests/launch.rs
---

## Goal
Once `bmac launch` has started the game, Ctrl+C in the terminal stops it and `bmac` exits 0, even while `bmac` is
checking on the game's process.

## Acceptance
- [x] A test that fails before the fix: a SIGINT sent to bmac's process group while its `ps` is running does not make
      the process check fail. It does not depend on timing (a stand-in `ps` that waits, for example).
- [x] The `ps` that `launch/running.rs` starts no longer receives the terminal's Ctrl+C.
- [x] Any other helper process under `launch/` that shares bmac's process group is listed in the report, and fixed the
      same way if a Ctrl+C can turn it into a false error.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- How the game itself is stopped.

## Context
- Seen once in T-109's review under heavy load: `ctrl_c_in_the_terminal_reaches_only_bmac_which_stops_the_game` failed
  with `could not check the running game's process: ps failed for pid <pid> (signal: 2 (SIGINT))` and exit 1.
- `probe_with` in launch/running.rs starts `ps` without its own process group, so the terminal's SIGINT reaches both.
  std's `CommandExt::process_group(0)` needs no `unsafe`.

## Log
Goal narrowed to a started game: before that, `bmac launch` does not catch SIGINT on purpose, and Ctrl+C just ends it.
Builder (1682b03; Opus 5.6) gave `ps` its own process group; review (Fable 5.2) PASS. The full gate then failed with the original error with the fix in. Round 1 back to the builder: the test covers a `ps` that is already running, and a Ctrl+C while it starts is the first suspect.
Round 1 (d07b35e, e196656): a new process sits in bmac's group for a moment before it joins its own, so a SIGINT then still ends it (154 of 2000 aimed runs). `ps` is asked again, five tries in all. The game has the same window, and bmac called that a crash and exited 1: a game ended by SIGINT after a stop was asked for now reads as stopped. The main session keeps that second fix here: the Goal needs it, and how bmac stops the game is unchanged. Real CLI, signal aimed at the window: 11 failures in 900 before, 0 in 2460 after.
Review (Fable 5.2): PASS on e196656. No crash found that now reads as a normal stop: the app, `bmac stop` and other signals are unaffected. The reviewer could not reproduce the start window through the real CLI, only at unit level and in a C program (13 of 2000), so the 0 in 2460 rests on the builder's uncommitted harness. Accepted: a hand-sent SIGINT to the game with a Ctrl+C right after it reads as stopped; SIGTERM or Ctrl+Z to the whole group in that window is not handled.
Full gate, second run: every Rust test passed, the Ctrl+C ones included; four app tests failed on the T-123 stall. Not a round against this task; to be run again.
e1abe68 Merged. Full gate PASS on the third run; the first failed on the original bug, the second on the T-123 stall.
