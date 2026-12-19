---
id: T-071
title: Make the game quit cleanly when bmac stops it
milestone: M1
area: core
status: done
depends_on: [T-056]
e2e: false
paths:
  - core.lock
  - docs/upstream/client-cli.md
  - docs/upstream/patches.md
  - docs/upstream/core-build.md
---

## Goal
Stop gives the game a chance to save. Today the 1.26.71.1 client ignores SIGTERM, so every Stop is a SIGKILL after
T-056's 10 s grace and the world is never saved.

## Acceptance
- [ ] The engine (bmac-core, `bmac` branch of mcpelauncher-client) handles SIGTERM by asking the game to quit the way
      the game's own quit does (activity stop callbacks); the change is a commit there, and core.lock pins it.
- [ ] Live, main session: `bmac launch <id>` on 1.26.71.1, then SIGTERM to bmac: the game exits on its own well
      inside 10 s (no SIGKILL), bmac exits 0, and a world changed before the stop shows the change after a relaunch.
- [ ] docs/upstream/client-cli.md records the behaviour; patches.md lists the commit.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Changing T-056's grace or kill path.

## Context
- T-056 live check (2026-12-19): SIGTERM to the real client was ignored; Cmd+Q in the game quit it and bmac exited 0.
- Engine repos live in Riftal-Games (T-053); commits go on the `bmac` branches.
- Must land before the Stop button reaches players (T-065).

## Log
- 2026-12-19 Main session, live on bmac-core 6c15999: in a Creative world, walked forward, then SIGTERM to `bmac
  launch`; the game logged "SIGTERM: asking the game to quit" and "Application shutdown successfully" and was gone
  5.1 s later, bmac exit 0. Relaunched: the player stood where the walk ended (screenshots matched), so the world
  saved. Cmd+Q is `_Exit(0)` and does not save: follow-up.

## Result
Merged 1bd0414 (2026-12-19), full gate PASS. mcpelauncher-client `bmac` ad61496 (SIGTERM sets an atomic flag; the
looper calls `requestExitGame`, which runs the activity's stop callbacks); bmac-core `ng` a4498cf; core.lock pins
it. Live: the game quits by itself 0.7 s after SIGTERM at the start screen and 5.1 s in a world, bmac exit 0, and
the world kept the player's position after a relaunch. Cmd+Q and the close button still `_Exit(0)` without saving:
T-072.
