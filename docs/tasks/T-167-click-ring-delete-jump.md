---
id: T-167
title: No keyboard ring after a mouse click, no jump after deleting the last version
milestone: M5
area: ui
status: done
depends_on: [T-154]
e2e: false
paths:
  - ui/src/**
  - e2e/specs/versions-last.e2e.ts
---

## Goal
A player who uses the mouse sees no keyboard focus ring, also right after bmac starts, and deleting the last version of
a long list leaves the view where it was.

## Acceptance
- [ ] The report names the cause of the ring, shown in WebKit and not guessed.
- [ ] After a fresh start, a mouse click on any tab, sidebar item, header button or Settings button shows no ring. The
      same after the window loses and regains focus, and after a dialog opened by mouse closes.
- [ ] With the keyboard every ring still shows, from the first Tab after a start, also when a click came before it.
- [ ] Deleting the last version at the bottom of a long list keeps the view at the list's end, and focus goes to the
      version above it. With no version left it goes to the heading. The same for the last row in the content tabs,
      if it jumps too.
- [ ] Tests for both, failing without the change, where a unit test can show it.
- [ ] `scripts/gate.sh fast` and the whole E2E suite pass, with e2e/specs/keyboard.e2e.ts unchanged.

## Out of scope
- New focus styles. Where focus goes in every other case (T-152 to T-154 decided it).

## Context
- Seen on 2026-12-24 in the debug app of 1189997 with real mouse clicks: start bmac, click Resource packs, and the tab
  has the green ring. The next click, on Add-ons, has it too. After a click on the profile in the sidebar, a click on
  Worlds shows none. In an earlier start the first clicks were on Settings and the profile, and no ring showed.
- The ring is `focus-visible:` in ui/src/library/motion.ts and ui/src/google/styles.ts. WebKit does not focus a button
  on a click by itself, so something on the tab does (ui/src/library/ContentTabs.tsx, Radix Tabs). WebKit's rule for
  focus set by script, when nothing had focus before, is one possible cause; not proven.
- The jump is in ui/src/library/SettingsVersions.tsx, where focus goes to the heading when no row is below the deleted
  one: 13 versions at 800x520, delete the last while at the bottom, and the pane goes from 613 to 0. T-154's rule for a
  player who scrolled away stays.
- versions-last.e2e.ts expects the heading to get focus after the bottom of two versions is deleted. This task changes
  that rule, so it changes that test with it.

## Log

Build (Sonnet 5.6), review (Opus 5.6): round 1 FAIL (the ring stayed on menu buttons, as the main session had narrowed the fix to the tabs), then fixed for the whole page with a mark on the root element while the pointer is in use, round 2 PASS. E2E 15 of 15. Cause: Radix gives focus by script, and WebKit shows the ring for that until a click has focused something. Gaps: no test notices if main.tsx stops calling markPointer; after a mouse press the ring may stay hidden for VoiceOver, Full Keyboard Access and Switch Control, not checked; mouse results come from an off-screen WebKit window.
