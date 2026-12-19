---
id: T-095
title: Make the restored-game poll test count only its own checks
milestone: M1
area: ui
status: in_progress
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
