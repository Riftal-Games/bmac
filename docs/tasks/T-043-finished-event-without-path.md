---
id: T-043
title: Stop sending the version folder's path to the UI when a download finishes
milestone: M3b
area: backend
status: in_progress
depends_on: [T-042]
e2e: true
paths:
  - src-tauri/src/download.rs
  - src-tauri/src/download/**
---

## Goal
No download event carries a file system path: `finished` holds only `apks_left`.

## Acceptance
- [ ] `finished` serialises to `{"event":"finished","apks_left":n}`; the serialisation test asserts there is no
      `path` key.
- [ ] A test runs a full fake download into a temp data folder and checks that no event's JSON contains that
      folder's path.
- [ ] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4475 scripts/gate.sh full` pass.

## Out of scope
- The CLI, which still prints the folder: it is the user's own terminal.

## Context
- ADR-008: no file paths in the UI. T-042 stops the UI reading `path`, so this can merge after it without breaking
  the app.

## Log
