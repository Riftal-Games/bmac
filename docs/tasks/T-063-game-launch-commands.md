---
id: T-063
title: Expose starting and stopping the game as Tauri commands
milestone: M1
area: backend
status: in_progress
depends_on: [T-061, T-062]
e2e: false
paths:
  - src-tauri/src/lib.rs
  - src-tauri/src/game.rs
  - src-tauri/src/game/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
The app starts a profile's game, receives its log lines and its exit over one channel, and can stop it. The commands
are thin wrappers over launcher-core's launch, follow and stop.

## Acceptance
- [ ] `game_launch(profileId, onEvent: Channel<GameEvent>)` checks first. When the check is not ready it fails with
      that state's kind and sends no event. Otherwise it sends `started`, then `log {lines}` batched at most every
      100 ms, then exactly one `exited {outcome}`, where `outcome` is `quit`, `stopped`, `incompatible` or
      `crashed`. It resolves once the game has started; the events go on after.
- [ ] `game_stop() -> bool` stops the running game through launcher-core's stop path, including one started by the
      CLI, and returns whether one was running.
- [ ] New `ErrorKind`s, each commented: `no_version`, `not_installed`, `no_recipe`, `engine_missing`,
      `files_missing`, `files_wrong`, and `playing` for a launch while a game runs. The kinds test covers them.
- [ ] `cargo test -p bmac-app` passes, with tests against T-061's stand-in client: event order, batching, an exit
      with 51 gives `incompatible`, and a stop gives `stopped`.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Following the log of a game the app did not start (later). What happens to the game when the app quits: until
  Nasir decides, the app leaves it running. The log file and running record keep working without the app (T-057,
  T-058).

## Context
- Follow download.rs for the channel, the blocking pool and "a failed send means the page is gone; the game goes on".
- A log line can hold a local path. It goes only to the main window's channel, and the UI shows it only behind
  Details (T-066).

## Log
- 2026-12-19 Nasir: quitting bmac leaves a running game running.
- 2026-12-19 T-056 review: a dropped `Game` is never reaped, so a game that exits after bmac drops the handle stays a
  zombie until bmac exits. Keep the `Game` for the app's lifetime or reap it on a thread.
