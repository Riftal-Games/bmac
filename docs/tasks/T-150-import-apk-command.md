---
id: T-150
title: Import game APK files picked in a native panel through a Tauri command
milestone: M3b
area: backend
status: blocked
depends_on: [T-149, T-147]
e2e: false
paths:
  - src-tauri/src/lib.rs
  - src-tauri/src/version_import.rs
  - src-tauri/src/version_import/**
  - src-tauri/src/content/panel.rs
  - src-tauri/src/content/panel/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
The app can ask the player for APK files and import them through a thin `versions_import_apks` command.

## Acceptance
- [ ] `versions_import_apks() -> {name} | null` opens a panel that picks one or more `.apk` files; null when the
      player cancels. Main-window only; lib.rs, build.rs, main-window.toml and `ipc/tests.rs` agree.
- [ ] Errors: T-147's kinds, a kind for a missing split, and the sign-in and refusal kinds of a download if T-149 has
      the licence check. A test per kind.
- [ ] No path or file name crosses to the UI, in an answer or an error. A no-path test.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The UI (T-151).

## Context
- Blocked with T-149 on Nasir's answer to ADR-002 question 2.

## Log
