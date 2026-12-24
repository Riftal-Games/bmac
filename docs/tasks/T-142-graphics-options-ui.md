---
id: T-142
title: Choose a profile's graphics options beside its window size
milestone: M2
area: ui
status: dropped
depends_on: [T-141, T-133]
e2e: true
paths:
  - ui/src/ipc/profiles.ts
  - ui/src/ipc/profiles.test.ts
  - ui/src/library/**
---

## Goal
The window size sheet also holds the graphics options ADR-018 offers.

## Acceptance
- [ ] Typed wrappers for T-141's commands. Tests.
- [ ] The menu item and sheet are renamed "Window and graphics". Each option is one labelled control with no helper
      text, showing the saved value. Tests.
- [ ] Save writes only what changed. While the profile's game runs, the graphics controls are off with "Stop the game
      first" and the window size still saves. A failure shows one line. Tests.
- [ ] E2E: an option changed in the app is in the file T-140 writes and shown again after a relaunch.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Options ADR-018 drops.

## Context
- The sheet is T-133's.
- If window size becomes meaningless while fullscreen is on, turn its choices off; add no explanation.
- The window size sheet nearly fills the smallest window (800x520) with five sizes, and Sheet.tsx has no height limit or
  scroll. Adding to it needs a layout that keeps Save reachable there (T-133's review).

## Log

Dropped (Nasir, 2026-12-24): full screen stays with the green window button (ADR-018, option A).
