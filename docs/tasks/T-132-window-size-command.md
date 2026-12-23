---
id: T-132
title: Expose a profile's window size as a Tauri command
milestone: M2
area: backend
status: done
depends_on: [T-131]
e2e: false
paths:
  - src-tauri/src/lib.rs
  - src-tauri/src/profiles.rs
  - src-tauri/src/profiles/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
The app can save or clear a profile's window size through a thin `profiles_set_window` command.

## Acceptance
- [ ] `profiles_set_window(id, window: {width, height} | null) -> Profile`; main-window only, blocking pool; lib.rs,
      build.rs, main-window.toml and `ipc/tests.rs` agree.
- [ ] Errors: `unknown_profile`, `disk`, and one kind for a size outside T-131's limits. A test per kind.
- [ ] `cargo test -p bmac-app` passes with temp-folder tests: a saved size is in `profiles_list`, null clears it.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The UI (T-133).

## Context
- Shape as `profiles_set_version` in src-tauri/src/profiles.rs and its `*_from` function.
- An out-of-range size is its own error, `BadWindowSize` from `WindowSize::new`, not a `ProfileError`: take raw numbers,
  build the size, and map that error to its kind.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, no blocking findings. The changed guard test is as strict as before, shown by mutations. The command has not been called from a real web view yet; T-133's E2E does that. Full gate PASS.
