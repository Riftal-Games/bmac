---
id: T-144
title: Send a crash's cause with the app's exited event
milestone: M5
area: backend
status: later
depends_on: [T-143]
e2e: false
paths:
  - src-tauri/src/game.rs
  - src-tauri/src/game/**
---

## Goal
The app's `exited` event says why a crashed game ended.

## Acceptance
- [ ] `exited` carries `cause`: one of T-143's fixed names for a crash, null for every other outcome. The names are
      snake_case and hold no path or log text.
- [ ] `cargo test -p bmac-app game::` passes with a crash of a known cause, an unknown one, a quit and a stop, run
      with the stand-in client.
- [ ] The app of today, which ignores unknown fields, still shows its crash line (`pnpm -C ui test --run` passes
      unchanged).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The UI (T-145).

## Context
- `GameEvent::Exited` and `watch` in src-tauri/src/game.rs. ui/src/ipc/game.ts copies only `outcome` today.

## Log

Set aside (Nasir, 2026-12-24): the crash line stays as it is for now (ADR-019).
