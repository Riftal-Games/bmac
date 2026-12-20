---
id: T-089
title: Offer Download when an installed version's launch files are missing
milestone: M3b
area: ui
status: in_progress
depends_on: [T-088]
e2e: true
paths:
  - ui/src/library/**
  - ui/src/game/**
---

## Goal
When the profile's version is installed but the game check says its launch files are missing or wrong, the header's
main action is Download, and once that download finishes the game is checked again so Play turns on.

## Acceptance
- [ ] `mainAction`: an installed version whose check is `files_missing` or `files_wrong` gives Download (off only for
      the reasons `downloadBlock` already has: signed out, terms, another download), not the greyed Play. The other
      blocked states keep the greyed Play. Tests in headerAction.test.ts.
- [ ] Pressing it starts `versions_download` for that version, and the header shows the running download as it does
      for a version not yet installed. Test.
- [ ] A `finished` download runs the game check again even though the installed list is unchanged (for example a
      `checkKey` part that changes per finished download), and Play turns on when the check says `ready`. Test.
- [ ] A failed download of an installed version's launch files shows its failure line and Retry
      (`downloadFailureLines`), not Play. Test.
- [ ] The header no longer shows the "Not downloaded" badge: the main action already reads Download. The sidebar's
      version line keeps "· Not downloaded". Tests updated.
- [ ] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` pass (the existing specs unchanged).

## Out of scope
- Labels for the launch-file rows (T-090). The overall bar (T-042). Any new screen text: the button reads Download,
  and no line explains launch files (UI copy rule: only what the player acts on).

## Context
- headerAction.ts returns `play(game)` for every installed version today; gameView.ts turns the check into a reason
  string, so the state itself has to reach `mainAction`.
- Library.tsx builds `useGameSession`'s `checkKey` from the version, the installed list and the saving flag.
- A terms failure still only re-reads the terms and never accepts them (useLibraryDownload.ts).
- ADR-008: the header's main action is Sign in to play, Download or Play.

## Log
- 2026-12-21 Nasir, on the Mac Studio build: the header's "Not downloaded" badge has no point. Added here because it
  is in the same files.
