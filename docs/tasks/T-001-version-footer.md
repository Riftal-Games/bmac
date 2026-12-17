---
id: T-001
title: Show the app version in a window footer
milestone: M0
area: ui
status: done
depends_on: []
e2e: false
paths:
  - ui/src/**
---

## Goal
The launcher version moves out of the centre card into a slim footer along the bottom of the window,
so later screens can reuse the frame. This is the trial task that proves the task loop end to end.

## Acceptance
- [x] `pnpm -C ui test --run` passes, including a test that the version badge is inside the footer (`contentinfo` landmark)
- [x] The footer shows designed loading and error states, each covered by a test
- [x] `scripts/gate.sh fast` passes
- [x] `pnpm -C e2e test` still passes (the existing spec finds `[data-testid="app-version"]`)

## Out of scope
- Any backend change, new Tauri commands, new screens

## Context
- ui/src/App.tsx, ui/src/useAppVersion.ts, ui/src/styles/tokens.css
- e2e/specs/app-version.e2e.ts (read only; keep the `data-testid`)

## Log
- 2026-12-17 builder (ui-builder): footer in `ui/src/WindowFooter.tsx` with loading, error (with Retry) and ready states;
  `useAppVersion` returns `{ state, retry }`. 4 Vitest tests, all failing against the old code. Fast gate and
  `pnpm -C e2e test` green. No screenshot: `screencapture` lacks Screen Recording permission in agent shells.
- 2026-12-17 reviewer: PASS. Re-ran gate fast and E2E; confirmed the 4 tests fail without the change. Non-blocking:
  retry test does not assert the loading state between click and answer (`ui/src/App.test.tsx:39`); easing curve
  duplicates the `--ease-out` token (`ui/src/WindowFooter.tsx:7`).
- 2026-12-17 e2e: not required (`e2e: false`); the existing spec still finds `[data-testid="app-version"]`.
- 2026-12-17 merged as 96db640 via `scripts/task-finish.sh` (rebase, full gate PASS, squash, push).
  Loop fixes from this trial, on main: E2E screenshots via WebDriver (`BMAC_SCREENSHOTS=1`), guard hook hardened and
  tested by the gate. WebDriver screenshots include a blank 32 pt strip at the bottom (the title bar height); the
  footer itself is flush with the viewport (measured `footer.bottom == innerHeight == 688`).
