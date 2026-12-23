---
id: T-139
title: Delete installed game versions from Settings
milestone: M5
area: ui
status: done
depends_on: [T-138, T-160]
e2e: true
paths:
  - ui/src/ipc/versions.ts
  - ui/src/ipc/versions.test.ts
  - ui/src/library/**
  - ui/src/versions/**
  - e2e/**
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
      to finish". While a delete runs, its row shows that it is working and the other Delete buttons and Download are
      off. Any other failure shows one line. Tests.
- [ ] `scripts/gate.sh fast` passes. E2E: a made-up version folder is deleted from Settings and a second one stays.

## Out of scope
- Sizes on disk. Any other setting: nothing else launcher-wide has a real effect today (planned 2026-12-23).

## Context
- SettingsPane.tsx shows only the bmac version. `useInstalledVersions.ts` feeds the sidebar and VersionPicker.tsx; the
  same list must refresh after a delete, so the frame (Library.tsx) passes it in.
- Focus handling after a delete: T-117's Log.
- Answered (Nasir, 2026-12-23): yes, Settings lists the versions, each with Delete.
- `busy` from `versions_delete` (T-138) has three causes: a download, another delete, or another bmac that kept the
  versions folder in use for 30 seconds. The page can meet it without knowing which, for example after a reload, so the
  line for a rejected delete must be true for all three. A download pressed during a delete also gets `busy`, which
  ui/src/versions/downloadText.ts words as "Another download is running".
- Read the installed list again after every answer, failures included: after `disk` the version can be gone with some
  files left, which the next delete removes; after `unknown_version` it is already gone.
- A delete can wait: up to 30 seconds for another bmac, and for as long as a profile copy runs.

## Log

Build (Sonnet 5.6), review (Opus 5.6): PASS twice. E2E: real deletes of made-up versions passed in 9 of 9 runs. One of those runs failed in content.e2e.ts, because a window of another run took the focus and closed a menu (T-162). Not covered end to end: Delete, Download and Play while a download or a delete runs.
