---
id: T-066
title: Show the running game's log behind Details
milestone: M1
area: ui
status: done
depends_on: [T-065]
e2e: false
paths:
  - ui/src/library/**
  - ui/src/game/**
---

## Goal
While a profile's game runs, and after it ends until the next Play, a collapsed Details under the header shows the
game's log as it arrives.

## Acceptance
- [ ] Details is collapsed by default and appears only for the profile whose game runs or last ran. It is a
      disclosure button with `aria-expanded`, matching the download Details pattern (ADR-008). Tests.
- [ ] Expanded, it shows the lines from `log` events in a monospace, selectable region. It keeps the newest 5000 lines
      and follows the bottom unless the user has scrolled up; scrolling back down resumes following. Tests.
- [ ] Lines from many events in quick succession do not re-render the whole list per line. A test with 2000 lines
      in 20 batches checks the render count, or the region is virtualised.
- [ ] After `crashed`, the line from T-065 has a "Details" action that expands the log. Test.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Opening the log file, Copy all, search, or the log of a game the app did not start. Error summaries from the log
  (M5).

## Context
- The lead allows technical text behind a Details or developer affordance. Nothing about the log shows at rest:
  no line count, path or status row.
- The session state from T-065 owns the lines, so collapsing or switching profiles keeps them.

## Log

## Result
Merged (2026-12-19), full gate PASS. A collapsed "Details" (chevron, aria-expanded) under the header for the profile
whose game runs or last ran; it appears on `started` (never for a refused launch) and goes at the next Play. Expanded:
a monospace, selectable role=log region (aria-live off) with the newest 5000 lines, following the bottom unless the
player scrolled up; trimmed lines keep the view in place. The lines live in a store owned by the session; each batch
renders once (2000 lines in 20 batches draw 20 chunks). After a crash the crash line and Details share one row.
Strings: "Details", "Game log", "No lines yet". T-042's download Details should match or share this component.
