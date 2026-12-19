---
id: T-062
title: Expose the launch check as a Tauri command
milestone: M1
area: backend
status: done
depends_on: [T-059]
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
The app can ask, for any profile, whether its game can start. The answer is a fixed state the UI turns into Play,
Stop or a greyed Play with a reason.

## Acceptance
- [ ] `game_check(profileId) -> {state}`. `state` is `ready`, `no_version`, `not_installed`, `no_recipe`,
      `engine_missing`, `files_missing` or `files_wrong`, or `{state: "playing", profileId}` when any game runs
      (this profile's or another's). The command starts with `ipc::main_only` and runs on the blocking pool.
      lib.rs, build.rs and main-window.toml agree, and `ipc/tests.rs`'s source list includes game.rs.
- [ ] An unknown profile is `unknown_profile` and an unreadable data folder is `disk`, both as errors.
- [ ] `cargo test -p bmac-app` passes. Temp-folder tests cover each state (data folder passed as a value), and a
      test checks that no answer or error holds a path or a file name.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Starting and stopping (T-063). UI wrappers (T-064).

## Context
- Core API from T-059. Follow profiles.rs: a `*_from(data_dir, ...)` function that the command and the tests share.
- Missing and wrong launch files are `files_missing` and `files_wrong` with no detail. The player cannot act on
  which file it is, and `bmac launch --check` names it for developers.

## Log

## Result
Merged 470f1f5 (2026-12-19), full gate PASS. `game_check(profileId)` returns `{state}` (ready, no_version,
not_installed, no_recipe, engine_missing, files_missing, files_wrong) or `{state: "playing", profileId}`; errors
`unknown_profile`, `disk`, `internal`. Every LaunchError variant is matched without a wildcard and no path text is
passed on. Tests run in a re-exec'd child with BMAC_GAME_CLIENT and BMAC_LAUNCH_HASHES removed; ready/playing use
fake_game. An engine with its own graphics folder maps to engine_missing; debug-override errors map to internal.
