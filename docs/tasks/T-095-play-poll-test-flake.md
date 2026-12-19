---
id: T-095
title: Make the restored-game poll test count only its own checks
milestone: M1
area: ui
status: done
depends_on: [T-076]
e2e: false
paths:
  - ui/src/library/**
---

## Goal
`ui/src/library/Play.test.tsx` "restores Stop on mount for a game already running, and Play once it ends" fails
intermittently with one `game_check` call more than it counts (seen in the fast gate of T-077 and T-080:
"expected 3, got 4", about 1 in 3 standalone runs). Likely cause: since T-076 the check key also holds the
installed versions, so a check that runs when those arrive after the first check can land inside the test's
counting window. Find the real cause first. If the app runs a needless extra check, fix the app. Otherwise make
the test wait for the mount checks to settle before it counts.

## Acceptance
- [ ] The cause is named in the Log with evidence (which call is the extra one and what started it).
- [ ] The test passes 30 runs in a row: `cd ui && for i in $(seq 30); do npx vitest --run src/library/Play.test.tsx -t "restores Stop on mount" || break; done`, output pasted.
- [ ] The test still fails if polling never stops after the game ends (check by breaking the app on purpose, then restore).
- [ ] No other test weakened; `scripts/gate.sh fast` passes.

## Log
- 2026-12-19 Cause: the game check answers outside `act`; React shows Stop/Play at once but runs the effect that
  sets or clears the 2 s poll slightly later, and the test advanced the fake clock inside that gap. Traced with a
  wrapped setInterval/clearInterval over 32 loaded runs (13 failures): "expected 3, got 4" was a tick after Play
  showed, before the clear; "expected 1 to be 2" was a clock move before the poll was set. The mount always ran one
  check, so the T-076 key is not the cause and the app needs no fix.

## Result
Merged 911f2cb (2026-12-19), full gate PASS. Play.test.tsx waits for the poll to be set or cleared
(`pollRunning`) before moving the clock, in three tests. 30/30 runs pass; still fails if the poll is never cleared.
