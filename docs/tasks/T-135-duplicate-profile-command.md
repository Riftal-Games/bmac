---
id: T-135
title: Expose duplicating a profile as a Tauri command
milestone: M2
area: backend
status: done
depends_on: [T-157]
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
The app can duplicate a profile through a thin `profiles_duplicate` command.

## Acceptance
- [ ] `profiles_duplicate(id) -> Profile`; main-window only, blocking pool; lib.rs, build.rs, main-window.toml and
      `ipc/tests.rs` agree.
- [ ] Errors: `unknown_profile`, `playing`, `disk`, and for a failed copy `folder_unwritable` or `no_space`, as a
      content import gives, `changed` (the source changed during the copy) and `uncopyable` (a link or special file in
      the source). A test per kind; the existing mapping test is enough for `no_space`.
- [ ] `cargo test -p bmac-app` passes with temp-folder tests and a no-path test.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The UI (T-136). Progress events.

## Context
- Core API from T-134 and T-157. Shape as T-115.
- `DuplicateError` and `CopyError` (T-157) are the errors to map. The core refuses while any profile's game runs, not
  only the source's.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, 14 mutations caught, every error tried for real. Known: a disk that fills up only while profiles.json is written answers disk, not no_space, as profiles_create does.
