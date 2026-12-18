---
id: T-054
title: Put the sign-in window beside the game client bmac runs, and finish its live checks
milestone: M4
area: backend
status: done
depends_on: [T-052]
e2e: false
paths:
  - scripts/fetch-core.sh
  - crates/launcher-core/src/gamebundle/**
  - docs/upstream/core-build.md
  - docs/upstream/xbox-sign-in.md
  - crates/signin-window/**
---

## Goal
Every game client bmac starts finds `mcpelauncher-webview` beside it, so "Sign in now" opens bmac's window instead
of failing with Llama (0x80070057).

## Acceptance
- [ ] The engine install bmac builds or fetches has a release `mcpelauncher-webview` next to `mcpelauncher-client`,
      put there by the build step, and the T-049 helper bundle's client finds it (test for the path).
- [ ] Live on 1.26.71.1 through the helper bundle (main session, Deskward): "Sign in now" opens the window.
- [ ] Recorded in docs/upstream/xbox-sign-in.md: closing the window mid sign-in gives the game's error, not a hang;
      the window comes to the front over a full-screen game; a real sign-in result fits the 1024-byte limit (Nasir
      signs in; record only pass or fail, never the URL or its length). Passkeys move to the M4 token task.
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-052 (the helper, its argv contract and the cap), T-049 (helper bundle), ADR-003 option A.

## Log
- 2026-12-19 A real sign-in (Nasir, with 2FA) failed: the helper refused a result over 512 bytes (T-052's
  PIPE_BUF cap). This task raises the limit to the client's 1024-byte read; T-053 makes the client read to EOF.

## Result
Merged 2cacc1f (2026-12-19), full gate PASS. `fetch-core.sh` puts the release helper beside the client;
`bmac game-bundle` refuses a client without one. The helper's result limit is 1024 bytes (a real sign-in passed),
it runs as an accessory app so it opens over a full-screen game, and its menu has no Hide. Live: cancel passed
windowed and full screen, full screen passed, Cmd+H does nothing. Paste and passkeys not tried (token task).
