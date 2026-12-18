---
id: T-035
title: Expose the profile store as Tauri commands
milestone: M3b
area: backend
status: done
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
- [x] Commands: `profiles_list() -> [{id, name, version}]`, `profiles_create(name, version: string | null) ->
      profile`, `profiles_rename(id, name) -> profile`, `profiles_set_version(id, version) -> profile`,
      `profiles_delete(id) -> null`. Each starts with `ipc::main_only(window.label())` and runs on the blocking
      pool; `ipc/tests.rs`'s source list includes the new file, and lib.rs, build.rs and main-window.toml agree.
- [x] Errors are fixed kinds: new `bad_profile_name`, `unknown_profile`, `last_profile`, and the existing `bad_name`
      (version), `disk` and `unusable` (unreadable or newer file). The kinds test covers the new strings.
- [x] `cargo test -p bmac-app` passes, with temp-folder tests for each command (data folder passed as a value) and a
      test that no output or error holds the data folder's path.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- UI wrappers (T-037). Anything per-profile beyond id, name and version.

## Context
- Core API from T-033. Follow `versions_remote_from` and `download.rs` for the shape: a `*_from(data_dir, ...)`
  function the command and the tests share.
- `ErrorKind` comments say what each kind means to the UI (ipc.rs).
- Runs in parallel with T-036 (T-036 touches only download.rs among src-tauri files) and with UI tasks.

## Log
- 2026-12-18 main session, from T-033's review: `ProfileError` also has `Versions`, `LinkedFolder` and `LinkedFile`; map them (and any I/O variant) to `disk`. Every variant must be mapped explicitly.
- 2026-12-18 backend-builder: `profiles_list/create/rename/set_version/delete`, each `main_only` first, blocking
  pool, shared `*_from(data_dir, …)` for tests. New kinds `bad_profile_name`, `unknown_profile`, `last_profile`;
  `BadVersion` → `bad_name`; linked/read/write/versions → `disk`; `Invalid`/`NewerSchema` → `unusable`.
- 2026-12-18 reviewer: PASS, no required fixes. Noted (not from this task): `cargo test --release -p bmac-app` has 7
  failures in google/download tests on main too, because they rely on debug-only overrides; the gate excludes
  bmac-app from release steps by design (T-025). Test temp folders are not cleaned up.
- 2026-12-18 merged as 4e39a38 via task-finish (full gate with E2E PASS).
