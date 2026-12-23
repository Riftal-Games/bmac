---
id: T-138
title: Expose deleting an installed game version as a Tauri command
milestone: M5
area: backend
status: done
depends_on: [T-137]
e2e: false
paths:
  - src-tauri/src/lib.rs
  - src-tauri/src/download.rs
  - src-tauri/src/download/**
  - src-tauri/src/tests.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
The app can delete an installed game version through a thin `versions_delete` command.

## Acceptance
- [ ] `versions_delete(name) -> null`; main-window only, blocking pool; lib.rs, build.rs, main-window.toml and
      `ipc/tests.rs` agree.
- [ ] Errors: `bad_name`, `unknown_version`, `playing`, `busy` while the app downloads a version, `folder_unwritable`,
      `disk`. A test per kind.
- [ ] `cargo test -p bmac-app` passes with temp-folder tests and a no-path test.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The UI and its confirmation (T-139).

## Context
- Core API from T-137. `versions_installed` is in src-tauri/src/lib.rs, the download's `busy` in download.rs.
  Reuse the kinds in src-tauri/src/ipc.rs; shape as T-115.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, 19 mutations caught. A delete and a download share one place, and the second is refused at once. Not tried in a running app; T-139's E2E does that.
