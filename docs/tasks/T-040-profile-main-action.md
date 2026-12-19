---
id: T-040
title: Make the profile header's main action Download, Play or Sign in to play
milestone: M3b
area: ui
status: done
depends_on: [T-039]
e2e: true
paths:
  - ui/src/library/**
  - ui/src/versions/**
  - ui/src/App.test.tsx
---

## Goal
The profile header's main action matches the profile's version and the Google account: Sign in to play, Download,
or Play (drawn but off until launching exists).

## Acceptance
- [ ] Signed out or signing in: "Sign in to play" with the line "Use the Google account that owns the game." (A5); it
      starts the same sign-in as the corner. Signed in with the version installed: "Play", disabled, with a
      one-line reason linked by `aria-describedby`. Signed in, not installed: "Download". No version chosen: Download
      is off with "Choose a version". Tests for each.
- [ ] Download starts `versions_download` for the profile's version through one `useDownload` owned by the frame and
      shared with Get the game's rows: one download at a time across both, and switching profiles does not cancel
      it (test: no `versions_download_cancel` call). While it runs the header shows the existing progress panel and
      the sidebar line reads "<version> · Downloading".
- [ ] While terms are required, Download is off with "Accept Google Play's terms to download" and a "Review terms"
      button; other reasons (another version downloading, account check failed) show as one line. Tests.
- [ ] On `finished` the installed list is fetched again, so the action becomes Play. Test.
- [ ] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` pass (the E2E spec still downloads from
      Get the game).

## Out of scope
- Launching the game (M1, S-8). The overall progress bar (T-042). Removing Get the game (T-041).

## Context
- ADR-008: signed out, the main action reads "Sign in to play"; launching needs a signed-in Google account that owns
  the game (Nasir, 2026-12-18), and how ownership is checked is open (ADR-002). Until launch exists, Play is off.
- Reuse GetTheGame's `downloadBlock` rules (move them where both can use them); keep the T-021 behaviour that a
  `terms_not_accepted` or `terms_changed` failure only re-reads the terms, never accepts them.
- `useDownload` cancels on unmount, so it must live in the frame, not in the header.
- Mockups A1 (Play), A5 (Sign in to play).

## Log
- 2026-12-18 Nasir: the off Play button's reason reads "Playing isn't available yet".
- 2026-12-18 Nasir: the off Play looks like Play but greyed, with no line shown at rest. Clicking it (or Enter/Space) shows "Playing isn't available yet" under it for a few seconds. So the button stays focusable and clickable: `aria-disabled="true"`, not `disabled`; the line is announced through the existing live region. This replaces the always-visible reason for Play only; the other reasons stay as written.
- 2026-12-18 Nasir: the reason shows in a tooltip (Radix Tooltip) on the greyed Play: on hover, on keyboard focus, and on click/Enter/Space. It replaces the line under the button.
- 2026-12-18 from T-031 review: a version folder that exists but is incomplete is not listed as installed, yet `install` refuses it with `already_installed`. Give that error kind a message the player can act on (e.g. remove the broken version) or raise a backend follow-up; don't show a dead-end Download.

## Result
Merged 8d111e7 (2026-12-19), full gate PASS. The header's action is Sign in to play, Download or Play (greyed,
"Playing isn't available yet") with one download shared with Get the game; failures show one short player line
per kind (`downloadFailureLines`). `already_installed` on a folder the list does not show reads "This version can't
be used. Choose another version." until T-069. Not seen in the real app: the header's progress panel, that line,
focus after Accept.
