---
id: T-115
title: Expose deleting a world or pack as a Tauri command
milestone: M5
area: backend
status: in_progress
depends_on: [T-113, T-114]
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
The app can delete a world or pack through a thin `content_delete` command.

## Acceptance
- [ ] `content_delete(profileId, kind: "world" | "resource_pack" | "behavior_pack", id) -> null`; main-window only,
      blocking pool; lib.rs, build.rs, main-window.toml and `ipc/tests.rs` agree.
- [ ] Errors: `unknown_profile`, `unknown_item` (an unknown kind string too), `playing`, `disk`. Test per kind.
- [ ] `cargo test -p bmac-app` passes with temp-folder tests (the folder is gone after, a running record for the
      profile refuses) and a no-path test; `scripts/gate.sh fast` passes.

## Out of scope
- The confirmation, which is the UI's (T-117).

## Context
- Core API from T-113. Shape as T-106.

## Log
