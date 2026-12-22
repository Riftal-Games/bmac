---
id: T-127
title: Keep the profile header readable in the smallest window
milestone: M5
area: ui
status: in_progress
depends_on: [T-120]
e2e: true
paths:
  - ui/src/library/**
---

## Goal
In the smallest window the profile's name stays readable and no header text runs into the tabs.

## Acceptance
- [ ] At the smallest window size, signed out with no version chosen, the profile's name is readable (cut with an
      ellipsis if long) and "Use the Google account that owns the game." neither overlaps the tab row nor leaves the
      window.
- [ ] The same holds for each other line the header can show there: with a version chosen, while downloading, with a
      failure line, while playing, and with a name of the longest allowed length.
- [ ] At 1100x720 the header looks as it did.
- [ ] A check in the real app measures it: the name has a width, and the header's text and the tab row don't overlap.
      jsdom has no layout, so a unit test cannot show this.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- New copy. Another smallest window size.

## Context
- Seen by T-120's builder at 800x520: the name had no width and the hint wrapped to one word a line, down into the
  tabs. It measured the same without T-120's change.

## Log
