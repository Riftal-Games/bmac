---
id: T-035
title: Expose the profile store as Tauri commands
milestone: M3b
area: backend
status: in_progress
depends_on: [T-033]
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
The app can reach every operation of launcher-core's profile store through thin Tauri commands.

## Acceptance
- [ ] Commands: `profiles_list() -> [{id, name, version}]`, `profiles_create(name, version: string | null) ->
      profile`, `profiles_rename(id, name) -> profile`, `profiles_set_version(id, version) -> profile`,
      `profiles_delete(id) -> null`. Each starts with `ipc::main_only(window.label())` and runs on the blocking
      pool; `ipc/tests.rs`'s source list includes the new file, and lib.rs, build.rs and main-window.toml agree.
- [ ] Errors are fixed kinds: new `bad_profile_name`, `unknown_profile`, `last_profile`, and the existing `bad_name`
      (version), `disk` and `unusable` (unreadable or newer file). The kinds test covers the new strings.
- [ ] `cargo test -p bmac-app` passes, with temp-folder tests for each command (data folder passed as a value) and a
      test that no output or error holds the data folder's path.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- UI wrappers (T-037). Anything per-profile beyond id, name and version.

## Context
- Core API from T-033. Follow `versions_remote_from` and `download.rs` for the shape: a `*_from(data_dir, ...)`
  function the command and the tests share.
- `ErrorKind` comments say what each kind means to the UI (ipc.rs).
- Runs in parallel with T-036 (T-036 touches only download.rs among src-tauri files) and with UI tasks.

## Log
- 2026-12-18 main session, from T-033's review: `ProfileError` also has `Versions`, `LinkedFolder` and `LinkedFile`; map them (and any I/O variant) to `disk`. Every variant must be mapped explicitly.
