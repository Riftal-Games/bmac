---
id: T-001
title: Show the app version in a window footer
milestone: M0
area: ui
status: in_progress
depends_on: []
e2e: false
paths:
  - ui/src/**
---

## Goal
The launcher version moves out of the centre card into a slim footer along the bottom of the window,
so later screens can reuse the frame. This is the trial task that proves the task loop end to end.

## Acceptance
- [ ] `pnpm -C ui test --run` passes, including a test that the version badge is inside the footer (`contentinfo` landmark)
- [ ] The footer shows designed loading and error states, each covered by a test
- [ ] `scripts/gate.sh fast` passes
- [ ] `pnpm -C e2e test` still passes (the existing spec finds `[data-testid="app-version"]`)

## Out of scope
- Any backend change, new Tauri commands, new screens

## Context
- ui/src/App.tsx, ui/src/useAppVersion.ts, ui/src/styles/tokens.css
- e2e/specs/app-version.e2e.ts (read only; keep the `data-testid`)

## Log
