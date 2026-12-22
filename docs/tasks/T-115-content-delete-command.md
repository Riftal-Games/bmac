---
id: T-115
title: Expose deleting a world or pack as a Tauri command
milestone: M5
area: backend
status: done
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
- [x] `content_delete(profileId, kind: "world" | "resource_pack" | "behavior_pack", id) -> null`; main-window only,
      blocking pool; lib.rs, build.rs, main-window.toml and `ipc/tests.rs` agree.
- [x] Errors: `unknown_profile`, `unknown_item` (an unknown kind string too), `playing`, `disk`, and for a failed
      write what an import gives (`folder_unwritable` or `no_space`). Test per kind; the existing mapping test is
      enough for `no_space`.
- [x] `cargo test -p bmac-app` passes with temp-folder tests (the folder is gone after, a running record for the
      profile refuses) and a no-path test; `scripts/gate.sh fast` passes.

## Out of scope
- The confirmation, which is the UI's (T-117).

## Context
- Core API from T-113. Shape as T-106.

## Log
Builder (578e8f9; Opus 5.6): a thin call to `content::delete`, with every name passed through as given. A failed write keeps the mapping T-114 set for imports, so Acceptance was widened to it. Not called from the running app; T-117's E2E is the first real call.
Review (Fable 5.2): PASS. Called in a running debug app with made-up items: one real delete took exactly that folder, every wrong kind, id, profile or swapped argument changed nothing, and the sign-in window was refused. No test covers the order of the arguments in the command itself; T-117's E2E has to delete a real item.
7776b1f Merged. Full gate PASS.
