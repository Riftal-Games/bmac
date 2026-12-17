---
id: T-005
title: Show the downloadable game versions in the app
milestone: M3a
area: ui
status: in_progress
depends_on: [T-004]
e2e: false
paths:
  - ui/src/**
---

## Goal
A "Get the game" screen lists the versions that run on this Mac, newest first, through a typed wrapper in
`ui/src/ipc/versions.ts`. A toggle shows all versions, with betas and unsupported versions marked.

## Acceptance
- [ ] `pnpm -C ui test --run` passes, with tests (mocked IPC) for the loaded list, the empty list, the error state
      with Retry, and the "show all" toggle
- [ ] Loading, empty and error states are designed (no bare spinner or raw error text), each covered by a test
- [ ] Only `ui/src/ipc/` imports `@tauri-apps/api` (`pnpm -C ui lint` enforces it)
- [ ] `scripts/gate.sh fast` passes
- [ ] `pnpm -C e2e test` still passes (the existing spec finds `[data-testid="app-version"]`)

## Out of scope
- Download button and progress (T-021). Google account UI (T-019). New E2E specs (T-022).

## Context
- Developer-only for now (Nasir, 2026-12-17): the "Get the game" screen and everything after it stay hidden from
  normal users until ADR-005's distribution choices are made. Show it only in debug builds or when `BMAC_DEV=1`
  is set; the later UI tasks (T-019 to T-021) reuse the same switch.
- Command contract from T-004: `versions_remote(all: bool) -> [{ name, code, beta, runs_on_this_mac }]`.
- Existing frame and tokens: `ui/src/App.tsx`, `ui/src/WindowFooter.tsx`, `ui/src/styles/tokens.css`.
- Wording: no Minecraft logo or Minecraft name as a title (ADR-005 section D).

## Log
