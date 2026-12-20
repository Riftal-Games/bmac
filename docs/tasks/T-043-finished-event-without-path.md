---
id: T-043
title: Stop sending the version folder's path to the UI when a download finishes
milestone: M3b
area: backend
status: done
depends_on: [T-042]
e2e: true
paths:
  - src-tauri/src/download.rs
  - src-tauri/src/download/**
---

## Goal
No download event carries a file system path: `finished` holds only `apks_left`.

## Acceptance
- [x] `finished` serialises to `{"event":"finished","apks_left":n}`; the serialisation test asserts there is no
      `path` key.
- [x] A test runs a full fake download into a temp data folder and checks that no event's JSON contains that
      folder's path.
- [x] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4475 scripts/gate.sh full` pass.

## Out of scope
- The CLI, which still prints the folder: it is the user's own terminal.

## Context
- ADR-008: no file paths in the UI. T-042 stops the UI reading `path`, so this can merge after it without breaking
  the app.

## Log
- 2026-12-21 Review PASS. `failed` and `cancelled` carry only an error kind, so no path can ride on them; launcher-core's
  `NotDeleted { folder }` is dropped before the channel. First full gate failed once in launcher-core's
  `a_stop_from_another_thread_ends_the_wait_with_stopped` (EPERM): a real bug in `stop()`, now T-097. UI fixtures
  still send `finished` with `path`: T-098. Not this task: the game channel's `log` lines may hold paths (ADR-008).

## Result
Merged 79b1f65 (2026-12-21), full gate PASS (3 specs). `finished` is `{"event":"finished","apks_left":n}`; every fake
download test fails if any event holds the data folder.
