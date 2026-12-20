---
id: T-089
title: Offer Download when an installed version's launch files are missing
milestone: M3b
area: ui
status: done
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
- [x] `mainAction`: an installed version whose check is `files_missing` or `files_wrong` gives Download (off only for
      the reasons `downloadBlock` already has: signed out, terms, another download), not the greyed Play. The other
      blocked states keep the greyed Play. Tests in headerAction.test.ts.
- [x] Pressing it starts `versions_download` for that version, and the header shows the running download as it does
      for a version not yet installed. Test.
- [x] A `finished` download runs the game check again even though the installed list is unchanged (for example a
      `checkKey` part that changes per finished download), and Play turns on when the check says `ready`. Test.
- [x] A failed download of an installed version's launch files shows its failure line and Retry
      (`downloadFailureLines`), not Play. Test.
- [x] The header no longer shows the "Not downloaded" badge: the main action already reads Download. The sidebar's
      version line keeps "· Not downloaded". Tests updated.
- [x] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` pass (the existing specs unchanged).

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
- 2026-12-21 Builder: `gameView` gains `missing_files`; each check answer carries the key it was made for, and a
  launch-files answer from an older key reads as checking, so Download doesn't flash back after a finish. A finished
  download bumps `finishes`, which is part of the check key. The header badge lived in ProfilePane.tsx. Review FAIL
  once: after T-090 a new test looked for a "graphics" bar, which main shows as "Other files". Fixes: rebased, the
  test uses `OTHER_FILES`, a test for a launch refused with files_missing/files_wrong, and MainAction closes a greyed
  Play's tooltip when the button stops being one. No E2E spec reaches missing launch files yet (T-093).

## Result
Merged da4adee (2026-12-21), full gate PASS (3 specs). A version with missing or wrong launch files shows Download;
when it finishes the game is checked again and Play turns on. The header no longer shows "Not downloaded".
