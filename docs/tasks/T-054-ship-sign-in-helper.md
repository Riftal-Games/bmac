---
id: T-054
title: Put the sign-in window beside the game client bmac runs, and finish its live checks
milestone: M4
area: backend
status: in_progress
depends_on: [T-052]
e2e: false
paths:
  - scripts/fetch-core.sh
  - crates/launcher-core/src/gamebundle/**
  - docs/upstream/core-build.md
  - docs/upstream/xbox-sign-in.md
---

## Goal
Every game client bmac starts finds `mcpelauncher-webview` beside it, so "Sign in now" opens bmac's window instead
of failing with Llama (0x80070057).

## Acceptance
- [ ] The engine install bmac builds or fetches has a release `mcpelauncher-webview` next to `mcpelauncher-client`,
      put there by the build step, and the T-049 helper bundle's client finds it (test for the path).
- [ ] Live on 1.26.71.1 through the helper bundle (main session, Deskward): "Sign in now" opens the window.
- [ ] Recorded in docs/upstream/xbox-sign-in.md: closing the window mid sign-in gives the game's error, not a hang;
      the window comes to the front over a full-screen game; what Microsoft's page does with passkeys; a real
      sign-in result fits the 512-byte cap (Nasir signs in; record only pass or fail, never the URL or its length).
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-052 (the helper, its argv contract and the cap), T-049 (helper bundle), ADR-003 option A.

## Log
