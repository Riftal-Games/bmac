---
id: T-143
title: Name a crash's cause from the game's exit and log
milestone: M5
area: backend
status: later
depends_on: [S-19]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-core/examples/fake_game.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
---

## Goal
When a game crashes, `bmac launch` prints the cause ADR-019 defines for it.

## Acceptance
- [ ] A fixed set of causes in launcher-core, exactly ADR-019's, plus one for unknown. The function takes the outcome
      and the log and holds no path or log text in its answer.
- [ ] `cargo test -p launcher-core launch::` passes with a test per cause from ADR-019's excerpts, one per near miss it
      warns about, and one log with bytes that are not UTF-8.
- [ ] A long log is read within a fixed memory bound, and a log that cannot be read gives the unknown cause, never an
      error in place of the outcome. Tests.
- [ ] `fake_game` can print a given crash text before it exits, and `bmac launch` with it ends in
      `bmac: crashed: <cause>` (output pasted).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The app's event (T-144) and lines (T-145). Reading older kept logs. Changing which exits count as crashes.

## Context
- `Outcome` and `Crash` in launch/game.rs; the log's path is on `GameLog` and in the running record; `follow` in
  launch/log.rs already hands over each line, so a check can run on the lines as they pass.
- Run `bmac launch` with `fake_game` as a debug build with `BMAC_DATA_DIR` set to a test data folder, as
  crates/launcher-cli/tests/launch.rs does. No real launch is needed.
- ADR-019 names one cause, `game_files`. Whether that is worth T-143 to T-145 is Nasir's decision (asked 2026-12-23);
  do not start before his answer. The function also needs the launch's substitute names.

## Log

Set aside (Nasir, 2026-12-24): the crash line stays as it is for now (ADR-019).
