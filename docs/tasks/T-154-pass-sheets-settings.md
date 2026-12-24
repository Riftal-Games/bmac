---
id: T-154
title: Make the sheets and Settings usable without a mouse
milestone: M5
area: ui
status: done
depends_on: [T-153]
e2e: false
paths:
  - ui/src/versions/Download.tsx
  - ui/src/library/**
  - ui/src/google/**
  - ui/src/styles/**
---

## Goal
Every sheet, every confirmation and the Settings page pass T-152's design and keyboard check, in the running app.

## Acceptance
- [ ] The report has a row per surface (New profile, Rename, window size, each delete confirmation, Google Play's
      terms, Settings) with first focus, Tab order, Enter, Escape and where focus goes after, before and after.
- [ ] Focus never leaves an open sheet and never lands on nothing when it closes; a delete confirmation does not start
      on its Delete button. Tests for what had to change.
- [ ] Screenshots of each surface at the smallest and default window size, one with its longest failure line, show
      nothing cut off or overlapping.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Google's own sign-in window. The native file panels. New features.

## Context
- Screenshots come from the E2E WebDriver into e2e/screenshots, not from screen recording (T-152's Context).
- The check is in T-152's Context. Sheets share Sheet.tsx and ConfirmDelete.tsx, so fix there first.
- From T-148, in Settings: a version delete's failure line is lost if the player leaves Settings while the list is read
  again (useDeleteVersion.ts; an import keeps its line then). An import that fails while the pane is scrolled down puts
  its line out of view. A finished import is announced only by the button's name.
- From T-151: signing out while Retry under Import is busy puts focus on Import instead of "Sign in"
  (ui/src/library/SettingsVersions.tsx takes focus before the account corner can).
- From T-151: Google's terms dialog says "Read them, then accept to download." also when it opens from Settings, after
  "Accept Google Play's terms to import".
- From T-152: while a download unpacks, focus moves to its card, which shows no ring. It is in
  ui/src/versions/Download.tsx, which this task may change for that.
- From T-151: with Google's terms waiting or its setup failed, Settings shows the reason and its button under Import to
  everyone who is signed in, also to a player who only plays offline and imports nothing. Judge whether it should show
  only once the player goes for the APK import, without losing the button for a player on a fresh Mac.
- From T-153: two red buttons have their own styles and fall short of 4.5 to 1: Sign out's confirmation when hovered
  (3.98, ui/src/google/styles.ts) and Delete in Settings when off (60% opacity, SettingsVersions.tsx, not measured).
  T-153's shared style passes.
- From T-153: Settings opens scrolled down, without its heading, when the profile's pane was scrolled down before.
  In the same way, another profile's page opens 17 px down after a switch from the end of a long list.
- From T-153: the pane's cue also shows when only the empty space under the last row is hidden (Settings with 4 versions
  at 800x520). Cosmetic; useScrollCues.tsx measures to the content's padded end.

## Log

Build (Sonnet 5.6), review (Opus 5.6): round 1 FAIL (the terms dialog's buttons left it at 800x520 with two notices; Google Play's line missing after a folder import), fixed with four small findings, round 2 PASS. The whole E2E suite 15 of 15 on the rebased branch, with T-155's keyboard spec unchanged. Left as they are: deleting the last version at the bottom of a long list moves the view to the top, as on main before; versions.e2e.ts needs google-download.e2e.ts before it. Not checked: VoiceOver, Tab with macOS Keyboard navigation off, real Google answers.
