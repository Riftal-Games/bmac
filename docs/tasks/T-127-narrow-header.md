---
id: T-127
title: Keep the profile header readable in the smallest window
milestone: M5
area: ui
status: done
depends_on: [T-120]
e2e: true
paths:
  - ui/src/library/**
---

## Goal
In the smallest window the profile's name stays readable and no header text runs into the tabs.

## Acceptance
- [x] At the smallest window size, signed out with no version chosen, the profile's name is readable (cut with an
      ellipsis if long) and "Use the Google account that owns the game." neither overlaps the tab row nor leaves the
      window.
- [x] The same holds for each other line the header can show there: with a version chosen, while downloading, with a
      failure line, while playing, and with a name of the longest allowed length.
- [x] At 1100x720 the header looks as it did.
- [x] A check in the real app measures it: the name has a width, and the header's text and the tab row don't overlap.
      jsdom has no layout, so a unit test cannot show this.
- [x] In a narrow window the header's parts don't move when the main action's label or a scrollbar changes, and the
      name doesn't move when a download starts or ends.
- [x] The profile pane can't be moved sideways, for example by selecting text in the open log and dragging past the
      window's right edge.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- New copy. Another smallest window size.

## Context
- Seen by T-120's builder at 800x520: the name had no width and the hint wrapped to one word a line, down into the
  tabs. It measured the same without T-120's change.

## Log
Builder (16c8285; Sonnet 5.6): below a window width of 1080 px the header wraps: the name keeps its place, the picker and main action go under it together when they don't fit beside it, and the hint takes its own line. Before, at 800x520 with no version chosen the name was 0 px wide, and 68 px in the other states with the controls shown. 19 states measured at 1100x720 are unchanged. Gate fast PASS, all five E2E specs pass. Accepted: below 1080 px the tabs move up by one line when the hint goes. Seen: the pane can be scrolled sideways by script; the reviewer looks at whether a player can do it.
Review (16c8285; Opus 5.6): PASS. 1248 layouts of the real pane in a WKWebView: below 1080 px nothing overlaps, has no width or leaves the window; at 1080 px and wider all 384 are as before. Two jumps: between about 831 and 855 px the buttons drop under the name when the sign-in spinner makes the main action wider, or when a scrollbar appears; and the name moves 6 px when a download starts. An older bug: selecting log text and dragging past the right edge slides the pane sideways (227 px at 800x520) and leaves it there; Tab does not. The main session added both to this task, since each is one class in the same file. Known and as before: at 1080 to 1100 px a name of 40 capital Ws pushes the hint into the tabs when signed out.
E2E (95a623f; Sonnet 5.6): PASS. e2e/header.ts measures the header at 800x520 in nine states that the google-download, play and library specs already reach; with the new classes taken away in the page, eight of the nine report problems. The changed specs passed 5 of 5 and the full suite 3 of 3. The main session read the code and looked at the nine screenshots. If "starts the download" ever fails under load: its header check runs while the game file is held, and the app gives up on that file after 30 s. The two added items and the jumps are with the builder; the suite runs again after that.
Fixes (b8277f0): under 900 px the name has a row of its own, its block keeps one height, and the pane clips sideways. In 196 layouts, with and without a scrollbar, no jump is left (42 before) and nothing differs at 1080 px and wider. With the log open at 800 px, `main.scrollLeft` stays 0 (227 before); a real drag past the window's edge was not tried. All five E2E specs and gate fast PASS. The main session read the diff and looked at two screenshots.
a02ad0d Merged. Full gate PASS. The sideways item rests on the reviewer's simulated drag with the same class injected, and on the builder's scroll check of the committed code.
