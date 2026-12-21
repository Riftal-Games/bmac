---
id: T-106
title: Expose the content tabs' remaining reads as Tauri commands
milestone: M5
area: backend
status: in_progress
depends_on: [T-102, T-105]
e2e: false
paths:
  - src-tauri/src/lib.rs
  - src-tauri/src/content.rs
  - src-tauri/src/content/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
  - crates/launcher-core/src/content/**
---

## Goal
The app can read a profile's packs and any world's or pack's icon through thin commands.

## Acceptance
- [ ] `content_packs(profileId) -> [{kind: "resource_pack" | "behavior_pack", id, name, version: string | null,
      hasIcon}]` (no uuid: the UI has no use for it). Main-window only, blocking pool; lib.rs, build.rs,
      main-window.toml and `ipc/tests.rs` agree.
- [ ] `content_icon(profileId, kind: "world" | "resource_pack" | "behavior_pack", id) -> string | null`: a
      `data:image/jpeg;base64,...` or `data:image/png;base64,...` URL, or null. An unknown kind string is `unknown_item`.
      Tests.
- [ ] New kind `unknown_item` (no world or pack has that id, as when it was deleted elsewhere); every `ContentError`
      variant mapped explicitly; the kinds test covers the new string.
- [ ] `cargo test -p bmac-app` passes, with temp-folder tests for both commands and a no-path test; `scripts/gate.sh
      fast` passes.

## Out of scope
- Import and delete commands (T-114, T-115).

## Context
- A data URL keeps the image off the file system for the webview: no asset protocol scope, no path in the UI
  (ADR-008). The 2 MiB cap is in launcher-core (T-105). Base64 encoding happens in launcher-core's `Icon` (base64 is
  already its dependency), so src-tauri stays a wrapper.

## Log
T-105 maps `ContentError::UnknownItem` to `disk` in src-tauri/src/ipc.rs as a stopgap; this task's `unknown_item` kind replaces that arm and its line in ipc/tests.rs.
Paths widened to crates/launcher-core/src/content/**: the Context puts the data URL encoding in launcher-core's `Icon`.
