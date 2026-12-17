---
id: T-004
title: Expose the remote version list as a Tauri command
milestone: M3a
area: backend
status: in_progress
depends_on: [T-003]
e2e: false
paths:
  - src-tauri/src/**
  - src-tauri/Cargo.toml
  - Cargo.lock
---

## Goal
The app has an async Tauri command `versions_remote(all: bool)` that returns the same list as
`bmac versions remote --json`, so the UI can show it.

## Acceptance
- [ ] `cargo test -p bmac-app` passes, including a test that the command's return type serialises to
      `[{ "name", "code", "beta", "runs_on_this_mac" }]`
- [ ] The command is `async` and runs the blocking fetch with `tauri::async_runtime::spawn_blocking`
- [ ] A network failure returns a string error that names no URL
- [ ] `src-tauri/src/lib.rs` holds no parsing or filtering logic (only calls into `launcher-core`)
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- UI (T-005). Caching. Any Google command.

## Context
- CLAUDE.md "Where things go": Tauri commands are thin wrappers.
- `launcher-core` reads `Endpoints::from_env()` (T-002), so a debug app build honours `BMAC_VERSIONDB_URL`; T-022's
  E2E spec relies on that.

## Log
