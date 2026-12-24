---
id: T-147
title: Import a game version folder picked in a native panel through a Tauri command
milestone: M3b
area: backend
status: done
depends_on: [T-146]
e2e: false
paths:
  - src-tauri/src/lib.rs
  - src-tauri/src/content.rs
  - src-tauri/src/content/panel.rs
  - src-tauri/src/content/panel/**
  - src-tauri/src/download.rs
  - src-tauri/src/download/**
  - src-tauri/src/version_import.rs
  - src-tauri/src/version_import/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
The app can ask the player for a game version folder and import it through a thin `versions_import` command.

## Acceptance
- [ ] `versions_import() -> {name} | null` opens a panel that picks one folder; null when the player cancels.
      Main-window only, blocking pool; lib.rs, build.rs, main-window.toml and `ipc/tests.rs` agree.
- [ ] No path crosses to the UI, in an answer or an error. A no-path test.
- [ ] Errors: a kind for a folder that is not a game version, `already_installed`, `busy` while a download or another
      import runs, `no_space`, `folder_unwritable`, `disk`. A test per kind; the existing mapping test is enough for
      `no_space`.
- [ ] A debug build takes the folder from an environment variable in place of the panel, for E2E, as the content
      panel does; a release build ignores it.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- APK files (T-150). Progress events. The UI (T-148).

## Context
- src-tauri/src/content/panel.rs: the open panel and its debug override (T-114). The download's `busy` state:
  src-tauri/src/download.rs.
- The function is `version_import::import_folder(data_dir, folder)`. `ImportError` holds no absolute path, but it names
  items inside the folder. `NotAVersion(..)` is the kind for a folder that is no game version; `Write` with
  `StorageFull` is `no_space`.
- content.rs is in the paths so that both commands can share the panel code, and download.rs so that the app's one place
  for version work has a name and a test that cover imports.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS twice. The answer adds five kinds to the task's list: not_a_version, own_folder, changed, uncopyable, too_large. An import counts as running from before the panel opens. The debug override is compiled only into debug builds; removing its three cfg lines together would pass the gate. Not verified: the real panel for this command and for content_import, whose panel code moved, including closing the window or quitting while it is open. T-148 checks it by hand.

2026-12-24, by hand with the real macOS panel (debug build of 1189997): only a folder can be picked, Cancel changes nothing, and a made-up version folder imports.
