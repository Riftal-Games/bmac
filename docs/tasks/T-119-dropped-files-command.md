---
id: T-119
title: Import files dropped on the window through a Tauri command
milestone: M5
area: backend
status: done
depends_on: [T-115]
e2e: false
paths:
  - src-tauri/src/lib.rs
  - src-tauri/src/content.rs
  - src-tauri/src/content/**
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
The app keeps the paths of the files last dropped on the main window, and `content_import_dropped(profileId)` imports
them, so the page never sends a path back.

## Acceptance
- [x] A window-event handler stores the paths of each `DragDropEvent::Drop` on the main window in app state, replacing
      any earlier drop; other windows' drops are ignored. Test through a function the handler calls.
- [x] `content_import_dropped(profileId) -> null | {added, failures}` (T-114's shape) takes the stored drop once: a
      second call, or a call more than 30 s after the drop, returns null. Files whose extension is not `.mcworld`,
      `.mcpack` or `.mcaddon` count as `not_content` failures. Tests.
- [x] lib.rs, build.rs, main-window.toml and `ipc/tests.rs` agree; a no-path test; `cargo test -p bmac-app` and
      `scripts/gate.sh fast` pass.

## Out of scope
- The UI's drop highlight (T-120).

## Context
- Tauri 2 delivers drops to Rust as `WindowEvent::DragDrop` (`Enter`, `Over`, `Drop`, `Leave`) when the window's
  `dragDropEnabled` is on, the default; tauri.conf.json leaves it on. The webview also gets the drop as an event with
  paths; the UI wrapper (T-120) reads only its type and never sends paths back. Taking paths only from the window's own
  event means the page cannot make bmac read a file the player did not drop.

## Log
Builder (f872f44; Opus 5.6): paths come only from the main window's `WindowEvent::DragDrop`, and a drop is taken once under a lock within 30 s. A drop without files clears the earlier one. In the running app, fake `tauri://drag-drop` events emitted by the page stored nothing. Open: whether a link the page itself makes draggable can arrive as a file drop. Not tried: a real drag from Finder.
Review (Fable 5.2): PASS. Events and drops faked by the main page stored nothing, and the sign-in window was refused every call. A link the page makes draggable: wry would accept a `file:` address from the drag pasteboard, and WebKit's main source refuses to put one there for a web page; not tried with a real drag. If it got through, only a world, pack or add-on file could be imported and the page would see its name, kind and icon. No test covers the handler's registration in lib.rs, so one real drop from Finder is needed (T-120).
c1b3d52 Merged. Full gate PASS.
