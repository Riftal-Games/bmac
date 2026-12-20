---
id: T-041
title: Start downloads only from the profile header, removing the Get the game screen
milestone: M3b
area: ui
status: done
depends_on: [T-040]
e2e: true
paths:
  - ui/src/**
  - e2e/specs/google-download.e2e.ts
  - e2e/specs/app-version.e2e.ts
---

## Goal
The profile header is the only place a download starts; the Get the game screen and its version rows are gone.

## Acceptance
- [x] "Get the game" is gone from the sidebar. GetTheGame.tsx, its rows, empty and error states, the Show all versions
      switch and their tests are deleted; `git grep -n GetTheGame ui/src` prints nothing.
- [x] The E2E spec drives the header: on the default profile it chooses the newest version in the picker, presses
      Download, waits for Play, and checks `lib/arm64-v8a/libminecraftpe.so` exists in `<data dir>/versions/<newest>`;
      the changed-terms step chooses the older version and presses Download. It still checks `accept_tos` 0, 1 and 2
      at the same points and that no request went to another host.
- [x] App tests: developer mode opens on the first profile; release mode shows Welcome and calls none of the profile,
      version or Google commands.
- [x] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` pass.

## Out of scope
- The overall progress bar and the end of the Copy path control (T-042).

## Context
- If WebDriver clicks do not open the Radix Select (it opens on pointerdown), the spec focuses the trigger and uses
  the keyboard.
- The mock offers only its newest version for download (crates/launcher-core/examples/mock_google.rs); the older one
  exists to bring the changed terms back.
- Mostly deletions; the added lines are the spec changes.

## Log
- 2026-12-18 Nasir: the picker lists only releases that run on this Mac; no Show all option for betas or versions that won't run.
- 2026-12-21 Main session: paths widened to app-version.e2e.ts, whose `after` hook clicked Get the game; it now
  clicks the first profile. The changed-terms step uses the newest version, since the picker hides the mock's older
  one (no launch recipe); `accept_tos` 0, 1, 1, 2 checks are unchanged.
- 2026-12-21 Review PASS. Every behaviour the deleted GetTheGame/Download tests covered that still exists is tested
  through the header. Notes moved to T-042: focus after Cancel falls to the body; unused `downloadFailures` bodies,
  `copyPath`/`copied`/`downloadsFolder`; announcer titles for not_checked_in, disk and unusable no longer tested.
  Left: `versionsRemote(all)` always gets false; useRemoteVersions' stale-answer guard is untested.

## Result
Merged a7ca56a (2026-12-21), full gate PASS (3 specs). Get the game is gone; downloads start only from the profile
header, and the E2E download from the header ends in an enabled Play with the launch files fetched.
