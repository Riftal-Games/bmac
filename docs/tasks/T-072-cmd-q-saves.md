---
id: T-072
title: Make Cmd+Q and the window's close button save the game before it exits
milestone: M1
area: core
status: done
depends_on: [T-071]
e2e: false
paths:
  - core.lock
  - docs/upstream/client-cli.md
  - docs/upstream/patches.md
  - docs/upstream/core-build.md
---

## Goal
Quitting the game window the Mac way keeps the player's progress. Today GLFW's close callback reaches
`WindowCallbacks::onClose`, which calls `_Exit(0)`, so the world is not saved.

## Acceptance
- [ ] In mcpelauncher-client's `bmac` branch, the close callback (Cmd+Q, the close button, the menu's Quit) asks the
      game to quit the same way T-071's SIGTERM path does, and the process exits only after the game's stop
      callbacks have run; a hang still ends (a bounded wait, then the old exit). bmac-core `ng` pins it; core.lock
      pins bmac-core.
- [ ] Live, main session: in a world, walk, then Cmd+Q; `bmac launch` exits 0; after a relaunch the player stands
      where the walk ended.
- [ ] docs/upstream/client-cli.md and patches.md record it.
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-071 Result and its builder's finding (`src/window_callbacks.cpp:81-83`).

## Log
- 2026-12-19 Main session, live on bmac-core 4ce3e33 (same code as e4ea80c, re-authored): in a Creative world, walked back, then Cmd+Q; the log shows
  "Window close: asking the game to quit" then "Application shutdown successfully" 3 s later; `bmac launch` exit 0.
  Relaunched: the player stood where the walk ended (screenshots matched).

## Result
Merged 2475717 (2026-12-19), full gate PASS (second run; the first failed on T-056's 500 ms stop-timing test under
load, unrelated; T-061 widens it). mcpelauncher-client `bmac` fc54b1d: the window-close callback calls
`requestExitGame` with a 10 s `_Exit(0)` fallback; bmac-core `ng` e4ea80c; core.lock pins it. Live: Cmd+Q in a world
saved the player's position. The first engine commits carried a personal email; they were re-authored with the
noreply identity and the old `task/T-072` branches deleted.
