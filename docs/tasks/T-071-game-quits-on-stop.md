---
id: T-071
title: Make the game quit cleanly when bmac stops it
milestone: M1
area: core
status: in_progress
depends_on: [T-056]
e2e: false
paths:
  - core.lock
  - docs/upstream/client-cli.md
  - docs/upstream/patches.md
---

## Goal
Stop gives the game a chance to save. Today the 1.26.71.1 client ignores SIGTERM, so every Stop is a SIGKILL after
T-056's 10 s grace and the world is never saved.

## Acceptance
- [ ] The engine (bmac-core, `bmac` branch of mcpelauncher-client) handles SIGTERM by asking the game to quit the way
      Cmd+Q does; the change is a commit there, and core.lock pins it.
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
