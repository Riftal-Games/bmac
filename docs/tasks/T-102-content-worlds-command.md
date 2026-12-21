---
id: T-102
title: Expose a profile's world list as a Tauri command
milestone: M5
area: backend
status: in_progress
depends_on: [T-101]
e2e: false
paths:
  - src-tauri/src/lib.rs
  - src-tauri/src/content.rs
  - src-tauri/src/content/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
The app can read a profile's worlds through a thin `content_worlds` command.

## Acceptance
- [ ] `content_worlds(profileId) -> [{id, name, lastPlayed: number | null, hasIcon}]`, the same list as `bmac content
      worlds --json` with camelCase keys. It starts with `ipc::main_only(window.label())` and runs on the blocking pool;
      lib.rs, build.rs, main-window.toml and `ipc/tests.rs`'s source list agree.
- [ ] Every `ContentError` variant is mapped explicitly: unknown profile to `unknown_profile`, a linked folder or a read
      failure to `disk`, an unreadable profiles file to `unusable`. Test.
- [ ] `cargo test -p bmac-app` passes, with temp-folder tests through a shared `content_worlds_from(data_dir, ...)`, and
      a test that no output or error holds the data folder's path.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Packs and icons (T-106). Import and delete commands (T-114, T-115). UI wrappers (T-103).

## Context
- Follow src-tauri/src/profiles.rs (T-035): a `*_from(data_dir, ...)` function the command and the tests share.
- ADR-008: no file paths reach the UI.

## Log
