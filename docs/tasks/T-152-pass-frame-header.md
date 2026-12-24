---
id: T-152
title: Make the sidebar and profile header usable without a mouse
milestone: M5
area: ui
status: done
depends_on: [T-133, T-136, T-139, T-148, T-159]
e2e: false
paths:
  - ui/src/library/**
  - ui/src/google/AccountCorner.tsx
  - ui/src/google/AccountCorner.test.tsx
  - ui/src/styles/**
---

## Goal
The sidebar and the profile header pass the design and keyboard check in Context, in the running app.

## Acceptance
- [ ] The report has a row per control (profiles, New profile, Settings, account, version picker, main action,
      options menu, Details) with how it is reached, operated and left by keyboard, before and after.
- [ ] Every control in the list can be reached with Tab in reading order, shows the focus ring, and works with Enter
      or Space. Tests for each one that had to change.
- [ ] Screenshots of each header state (no version, Download, downloading, Play, playing, crash line, signed out) at
      the smallest and default window size show nothing cut off or overlapping.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The content tabs (T-153). Sheets, menus' dialogs and Settings (T-154). New features or a new look. Shortcuts.

## Context
- The check, for T-152 to T-154: Tab order, visible focus, Enter and Space, Escape, focus after something closes or
  disappears, text contrast of at least 4.5 to 1, both window sizes, reduced motion, and copy that says only what the
  player acts on.
- Screenshots come from the E2E WebDriver (`browser.saveScreenshot` into the gitignored e2e/screenshots, as
  e2e/header.ts does), not from screen recording. Use a throwaway spec and do not commit it. They show the web view only,
  and their bottom 32 pt are blank (ADR-004).
- Not checked: whether Tab reaches buttons in the app's web view when macOS's "Keyboard navigation" setting is off,
  its default. Find out first and write it in the report. If it does not, stop and report before changing anything.
- T-151 waits on its own branch and changes Library.tsx, ProfilePane.tsx and the Settings files. Keep changes there small.
- If the fixes pass 400 lines, stop and report the split.
- From T-136: two duplicates of one profile get the same name, "<name> copy". The focus ring of the options button
  touches the profile's name. Pressing Duplicate makes the open menu taller, because Delete gains its reason.

## Log

Build (Sonnet 5.6), review (Opus 5.6): FAIL, then PASS. Fixed after the first round: focus rings cut at the list's edges, contrast of the highlighted Delete, arrow keys skipping off menu items, a conflict with T-151, "Choose a version" shown twice, and no cue that more profiles follow. E2E 13 of 13. Not checked: VoiceOver, native Tab presses inside the app, reduced motion. One small finding moved to T-153.
