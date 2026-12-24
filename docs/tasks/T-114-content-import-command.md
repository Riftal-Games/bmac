---
id: T-114
title: Import files the player picks in a native panel through a Tauri command
milestone: M5
area: backend
status: done
depends_on: [T-106, T-112]
e2e: false
paths:
  - src-tauri/Cargo.toml
  - Cargo.lock
  - src-tauri/src/lib.rs
  - src-tauri/src/content.rs
  - src-tauri/src/content/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
`content_import(profileId)` opens the macOS open panel for `.mcworld`, `.mcpack` and `.mcaddon` files and imports the
chosen ones into the profile, so no file path ever passes through the webview.

## Acceptance
- [x] `content_import(profileId) -> null | {added: [{kind, id, name}], failures: [ErrorKind]}`: null when the panel is
      cancelled; otherwise each chosen file is imported in turn and a failed file adds its kind to `failures` without
      stopping the rest. Main-window only; the panel opens off the main thread's command path (blocking pool) and is
      attached to the main window. lib.rs, build.rs, main-window.toml and `ipc/tests.rs` agree.
- [x] New kinds `not_content`, `unsupported_content`, `too_large`; `Playing` is `playing`; write failures go through
      `write_failure` (`no_space` or `folder_unwritable`); every `ContentError` variant mapped explicitly. Kinds test.
- [x] Debug builds only: `BMAC_PICK_FILES`, an absolute path to a text file, makes the command read one absolute path
      per line from it instead of opening the panel (an empty file is a cancel). A release build ignores it; a test
      checks both, as paths.rs does for `BMAC_DATA_DIR`.
- [x] `cargo test -p bmac-app` passes, with temp-folder tests through a `content_import_from(data_dir, profile, files)`
      that the command calls after the panel, a no-path test, and a test that no capability grants a `dialog:`
      permission.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Drag and drop (T-119). The UI (T-116).

## Context
- The panel: `tauri-plugin-dialog`'s Rust API (`app.dialog().file().add_filter(...).blocking_pick_files()`). Register
  the plugin but grant the webview none of its permissions, so the page cannot open panels or read paths itself.
  Tauri is held at 2.12.7 (PLAN.md, "Setup findings"): pin the newest tauri-plugin-dialog 2.x whose `tauri`
  requirement accepts 2.12.7 with `=` and a comment saying why. If none builds, use `rfd` at the version that plugin
  release uses. If neither builds, stop and report.
  Changed after the first review: use `rfd` directly. The plugin puts its script in every window, the Google sign-in
  window included, and a wrapper cannot stop it while `withGlobalTauri` is on.
- New crates (tauri-plugin-dialog is Apache-2.0 OR MIT; rfd and what it pulls in) go on ADR-005's licence review
  list; name them all in the Log for the main session.
- The override follows `BMAC_GAME_CLIENT` (debug-only, fixed for the app's run): E2E writes the fixture's path into
  the file before pressing Import (T-118).
- Why the backend opens the panel: ADR-008 keeps paths out of the UI, and a command that took a path from the page
  would let the page make bmac read any file.

## Log
T-110 maps its new `ContentError` variants to `disk` in src-tauri/src/ipc.rs as a stopgap; this task's kinds replace those arms and their lines in ipc/tests.rs.
From T-110: `too_large` covers `TooLarge`, `FileTooLarge`, `TooManyEntries` and `TooManyFolders` inside `ContentError::Archive`; `GameCheck` means bmac could not tell whether the game runs, and refuses.
Started before T-112 merged: T-112 keeps `content::import`'s signature and adds `ContentError::RepeatedPack` (an add-on with two packs of one kind and uuid), which maps to `not_content`. That arm goes in when this branch is rebased onto it.
Builder (f02e2d2; Opus 5.6): the panel opens as a sheet from the blocking pool, and the dialog plugin is registered through a wrapper that forwards neither its commands nor its page script (which replaces `alert` and `confirm` in every window). `BMAC_PICK_FILES` is absent from the release binary. New crates for ADR-005's licence review: tauri-plugin-dialog 2.8.4 (Apache-2.0 OR MIT, pinned: 2.9.0 needs Tauri 2.13), tauri-plugin-fs 2.7.1 (Apache-2.0 OR MIT, pulled in, never registered), rfd 0.17.2 (MIT). Not tried by hand: picking files, Cancel and the filter in the real panel.
Found, not caused here: a page with an HTML file input can still open WebKit's own upload panel (read in wry's source, not tried). bmac-app's release tests do not compile (`LaunchFiles::from_parts` in src-tauri/src/download/tests.rs is debug-only) and the full gate leaves them out, so the release half of the `BMAC_PICK_FILES` test was run by hand.
Review (Fable 5.2) of f02e2d2: PASS. No command let the page or the sign-in window open a panel, read a file or see a path; versions, licences and checksums of the three crates match crates.io. Sent back for one improvement: `rfd` instead of the plugin, to keep its script out of bmac's windows. Correction to the note above: T-112 also adds `ArchiveError::DirectoryTooLarge`, which maps to `too_large`.
Second build (d2731c0): `rfd` 0.17.2 (MIT) alone, through its async API, created on the main thread and waited for on the blocking pool. It is now the only new crate for ADR-005's review. Neither window has the plugin's script. No automated test would notice `ALLOW_OVERRIDE` being turned on for release builds; the release binary was checked by hand and lacks `BMAC_PICK_FILES`.
Second review (Fable 5.2) of d2731c0: PASS. With the real panel open the page and `app_version` still answer, and closing the main window ends the app cleanly. A second `content_import` waits behind the first, so T-116 must keep the button off while one runs. Not tried: picking, Cancel and the filter in the real panel, Cmd+Q with it open, and the main window going away while the sign-in window stays.
Rebased onto T-112 (8be5e17): `RepeatedPack` is `not_content`, `DirectoryTooLarge` is `too_large`, and a test imports a `.mcaddon` through `content_import_from`. The main session read the rebase's changes; the panel code is as reviewed.
3aece85 Merged. Full gate PASS.

2026-12-24, by hand with the real macOS panel (debug build of 1189997, made-up files): only .mcworld, .mcpack and .mcaddon can be picked, three at once import, Escape changes nothing and returns focus to Import, and Cmd-Q with the panel open ends the app with exit code 0 and imports nothing. Import opens again after a restart.
