---
id: T-169
title: Pass an input socket to the game from bmac launch
milestone: M1
area: backend
status: done
depends_on: [T-168]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/launch.rs
---

## Goal
`bmac launch <profile> --input-socket <path>` starts the game with the engine's `--input-socket <path>` (T-168), for
that launch only. The app never passes it, no setting stores it, and a launch without it is unchanged.

## Acceptance
- [x] `--dry-run` with the option prints the two extra `arg` lines; without it the output is the same as before.
- [x] A path that is not absolute, is longer than a Unix socket path allows (103 bytes), or already exists is refused
      with one clear line before anything starts. The engine checks the folder and creates the socket.
- [x] The help says what it does: a program run by the same user can then play the game through that socket.
- [x] Tests cover all of it, with the stand-in client where a launch is needed.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- The engine (T-168), core.lock, the app's UI and its Tauri commands, and any client for the socket.

## Context
- `launch_for` in crates/launcher-core/src/launch/mod.rs builds the arguments.
- Asked for by Nasir on 2026-12-29. Nothing is pushed until Nasir has looked at it.

## Log

Build and review: PASS in round 1 (review on Fable 5.2). Gate full PASS after T-168. Merged as 31ca102.
