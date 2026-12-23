---
id: T-133
title: Choose a profile's window size from its options menu
milestone: M2
area: ui
status: done
depends_on: [T-132]
e2e: true
paths:
  - ui/src/ipc/profiles.ts
  - ui/src/ipc/profiles.test.ts
  - ui/src/library/**
---

## Goal
The profile's options menu has "Window size", which opens a sheet to pick the size the game opens at.

## Acceptance
- [ ] `profilesSetWindow(id, window | null): Promise<Profile>`, rejections as a `ProfileErrorKind`; `Profile` has
      `window`. Tests.
- [ ] The sheet lists 1280 × 720 (the default), 1600 × 900, 1920 × 1080 and 2560 × 1440 with the saved one selected.
      A size saved from the CLI that is not in the list is shown as one more choice. Picking 1280 × 720 saves null.
      Tests.
- [ ] Save closes the sheet with focus back on the options button; Escape and Cancel change nothing; a failure shows
      one line in the sheet; a profile already gone closes it, as Rename does. Tests.
- [ ] E2E: a size picked in the app is in `profiles.json` in the test's data folder and still selected after a
      relaunch.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Typing a custom size. Graphics options (T-142). Resizing a game that is already running.

## Context
- ProfileOptions.tsx: the menu, `choose()` and the Rename sheet (Sheet.tsx) this follows. Copy lives in
  profileText.ts and says only what the player acts on.
- A running game keeps its size, so the item stays on while the game runs.
- Radix menus open on pointerdown; the E2E spec opens them with the keyboard (T-048 Context).
- A window larger than the screen opens partly off it (seen at 1600x900 on a 1512-point-wide display). Offer only the
  sizes that fit the screen the app is on, in points, plus the default and a size already saved.
- `profiles_set_window` takes `window` as `{width, height}` in whole numbers, or null. Leaving `window` out clears the
  size, so always send it. An out-of-range size rejects as `bad_window_size`. This task's E2E is the first real call.

## Log

Build (Sonnet 5.6), review (Opus 5.6): FAIL, then PASS. Round 1 fixed sizes that fit the full screen but not the space left by the menu bar, Dock and title bar, and took out a preview drawing the task did not ask for. E2E PASS: a picked size is in profiles.json and still selected after a relaunch. Full gate PASS.
