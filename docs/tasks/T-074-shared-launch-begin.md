---
id: T-074
title: One launch sequence shared by the CLI and the app
milestone: M1
area: backend
status: in_progress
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
