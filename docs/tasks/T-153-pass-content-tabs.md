---
id: T-153
title: Make the content tabs usable without a mouse
milestone: M5
area: ui
status: done
depends_on: [T-152]
e2e: false
paths:
  - ui/src/library/**
  - ui/src/styles/**
---

## Goal
The Worlds, Add-ons and Resource packs tabs pass T-152's design and keyboard check, in the running app.

## Acceptance
- [ ] The report has a row per control (tabs, Import, each row's menu, its Delete) with how it is reached, operated and
      left by keyboard, before and after.
- [ ] Tab reaches the tab strip once, arrows move between tabs, and a list of 50 worlds scrolls with the keyboard so
      the focused row is always visible. Tests for what had to change.
- [ ] Screenshots of each tab empty, with one item, with 50, with a 40-character name and with a failed import, at the
      smallest and default window size, show nothing cut off or overlapping.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The drop outline, which has no keyboard form; Import does the same. New features.

## Context
- The check is in T-152's Context. After T-152 because both can change the shared styles and menu parts.
- Screenshots come from the E2E WebDriver into e2e/screenshots, not from screen recording (T-152's Context).
- Files: ContentTabs.tsx, WorldsTable.tsx, PackList.tsx, RowMenu.tsx, contentParts.tsx.
- From T-139: at 1100x720 the sidebar cuts a profile's state off, as in "99.0.9.01 · Not downloa…". A real version
  name is as long.
- From T-152: when the profile list changes or the window shrinks while a row at the list's edge has focus, the cue there
  can cover part of its ring, or leave the row out of view, until the next Tab press (ProfileList.tsx). Scrolling the
  focused row to `nearest` again when the list's length or height changes would fix it. New lists here need the same.

## Log

Build (Sonnet 5.6), review (Opus 5.6): FAIL twice. First the view jumped back to the focused control at any size change; then, with that fixed, the cue below the profile list stayed on with nothing below it. Moved to Opus 5.6, review by Fable 5.2.

Third round (Opus 5.6), review (Fable 5.2): PASS. The content of each scroll area sits in one child that clips what is drawn past it, so a sliding highlight no longer counts as something to scroll to. Right in 482 checked states and 10 of 10 on both failing paths; 118 screenshots identical to before the clip. The sidebar is 256 px wide and draws no scroll bar in the profile list. E2E 14 of 14. Accepted: scrolling and resizing in the same moment can hold the view on the focused row. Not checked: VoiceOver, a real trackpad, a live window drag.
