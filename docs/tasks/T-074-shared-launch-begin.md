---
id: T-074
title: One launch sequence shared by the CLI and the app
milestone: M1
area: backend
status: done
depends_on: [T-063]
e2e: false
paths:
  - crates/launcher-core/src/launch/mod.rs
  - crates/launcher-core/src/launch/tests.rs
  - crates/launcher-cli/src/main.rs
  - src-tauri/src/game.rs
  - src-tauri/src/game/**
---

## Goal
`bmac launch` (launcher-cli main.rs) and the app's `game_launch` (src-tauri game.rs) each run the same steps:
check, claim, prepare, open_log, reader, start. Move them into one launcher-core function so the two cannot drift.

## Acceptance
- [ ] A launcher-core function (e.g. `launch::begin`) runs the sequence and returns the `Playing` handle and the log
      reader; the CLI and the app both call it.
- [ ] Existing CLI launch tests and bmac-app game tests pass unchanged in what they assert.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Any change in behaviour or error mapping.

## Context
- T-063 review finding 7.

## Log

## Result
Merged (2026-12-19), full gate PASS. `launch::begin(data_dir, engine_dir, profile_id, &mut steps)` runs check, claim,
prepare, open_log, reader and start, and returns the `Playing` handle and the log reader. A `Steps` trait (checked,
waiting, prepared, log_opened; no-ops by default, `NoSteps` for the app) keeps the CLI's Ctrl+C watch, waiting
message, stop-during-prepare exit and `log:` line where they were. Error text is unchanged; the claim is released on
every failure (tested without blocking).
