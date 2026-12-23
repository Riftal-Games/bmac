---
id: T-139
title: Delete installed game versions from Settings
milestone: M5
area: ui
status: todo
depends_on: [T-138, T-160]
e2e: true
paths:
  - ui/src/ipc/versions.ts
  - ui/src/ipc/versions.test.ts
  - ui/src/library/**
---

## Goal
The player can delete a game version from this Mac in Settings.

## Acceptance
- [ ] `versionsDelete(name): Promise<void>`, rejections as a typed kind. Tests.
- [ ] Under the heading "Game versions", one row per installed version, newest first, with a Delete button labelled
      "Delete <version>". With none installed the section is not shown. The bmac version line stays. Tests.
- [ ] Delete opens "Delete <version>?" with Cancel and Delete (ConfirmDelete.tsx). After it the row goes, focus moves
      to the next row's button or the page heading, and the profiles that use the version show "Not downloaded". Tests.
- [ ] While a game runs, Delete is off with "Stop the game first"; while a download runs, with "Wait for the download
      to finish". Any other failure shows one line. Tests.
- [ ] `scripts/gate.sh fast` passes. E2E: a made-up version folder is deleted from Settings and a second one stays.

## Out of scope
- Sizes on disk. Any other setting: nothing else launcher-wide has a real effect today (planned 2026-12-23).

## Context
- SettingsPane.tsx shows only the bmac version. `useInstalledVersions.ts` feeds the sidebar and VersionPicker.tsx; the
  same list must refresh after a delete, so the frame (Library.tsx) passes it in.
- Focus handling after a delete: T-117's Log.
- Before T-137 starts, the main session asks Nasir whether Settings should hold this list with Delete. It is the
  planner's proposal, not something he asked for.
- Answered (Nasir, 2026-12-23): yes, Settings lists the versions, each with Delete.

## Log
