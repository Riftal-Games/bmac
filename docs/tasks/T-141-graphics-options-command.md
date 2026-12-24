---
id: T-141
title: Expose a profile's graphics options as Tauri commands
milestone: M2
area: backend
status: dropped
depends_on: [T-140]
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
The app can read or set a profile's graphics options through thin commands over T-140's API.

## Acceptance
- [ ] `profiles_graphics(id)` returns the current options and `profiles_set_graphics(id, options)` saves them;
      main-window only, blocking pool; lib.rs, build.rs, main-window.toml and `ipc/tests.rs` agree. If ADR-018 keeps
      them in the profile, `profiles_list` carries them and only the set command is added.
- [ ] Errors: `unknown_profile`, `playing`, `disk`, `folder_unwritable`. A test per kind.
- [ ] `cargo test -p bmac-app` passes with temp-folder tests and a no-path test.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The UI (T-142).

## Context
- Shape as `profiles_set_version` in src-tauri/src/profiles.rs and its `*_from` function.

## Log

Dropped (Nasir, 2026-12-24): full screen stays with the green window button (ADR-018, option A).
