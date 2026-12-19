---
id: T-070
title: Drop the "can't be used" stopgap and give unwritable folders their own line
milestone: M3b
area: ui
status: done
depends_on: [T-069]
e2e: false
paths:
  - ui/src/library/**
  - ui/src/versions/**
  - src-tauri/src/ipc.rs
  - src-tauri/src/tests.rs
---

## Goal
After T-069 the header no longer needs its `already_installed` stopgap, and a folder bmac cannot write to is not
reported as "Not enough space to download."

## Acceptance
- [ ] The header's "This version can't be used. Choose another version." path and its refetch-on-`already_installed`
      logic are removed; `already_installed` refetches the installed list and the action becomes Play (test).
- [ ] `src-tauri` maps a linked folder (`LinkedFolder`) and a write failure that is not out-of-space to a new kind
      `folder_unwritable`; out-of-space stays `no_space` (tests in src-tauri).
- [ ] The header line for `folder_unwritable` is one short sentence the player can act on (suggested "Couldn't save
      the game files. Restart your Mac and try again."); `disk`'s line no longer claims a full disk unless the error
      is out-of-space (tests in profileText.test.ts).
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-069 review finding 1; T-040 Result. Minimal-copy rule (ADR-008).

## Log

## Result
Merged f050bcc (2026-12-19) by `scripts/task-finish.sh`, which merges only after the full gate passes; the gate log
was lost when the session's scratch folder was cleared. `already_installed` turns the action into Play; a linked
folder or a write failure that is not out-of-space is `folder_unwritable` ("Couldn't save the game. Restart your
Mac and try again."). Review notes left: a read-back failure after download also shows that line; extraction maps
`QuotaExceeded` to `unusable`; Get the game's `folder_unwritable` text names a folder.
