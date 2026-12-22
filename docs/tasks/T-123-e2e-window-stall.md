---
id: T-123
title: Keep the E2E app window drawing when it is covered or the Mac is busy
milestone: M5
area: infra
status: todo
depends_on: [T-107]
e2e: false
paths:
  - e2e/**
  - src-tauri/src/lib.rs
  - src-tauri/tauri.e2e.conf.json
---

## Goal
A full E2E run no longer stalls because the app's window stopped drawing.

## Acceptance
- [ ] The cause is shown, not guessed: the stall is reproduced on purpose (another window over the app, two runs at once,
      or load), and the report says which one it is.
- [ ] With the fix, that same reproduction passes 10 runs in a row. Paste the counts.
- [ ] Any change to the app is compiled only with the `e2e` feature.
- [ ] A stalled window ends the library spec with one clear failure, not 15 tests timing out over 14 minutes.
- [ ] `scripts/gate.sh full` passes.

## Out of scope
- Longer timeouts as the fix. Changing the app's animations.

## Context
- Seen once in 10 whole-suite runs during T-107's E2E check, at a load average of 100 to 190 with other E2E runs on the
  same Mac: `library: the options menu keeps Delete off for the only profile` failed with `[role="menu"] never finished
  fading in`, then every later library test timed out. All the failure screenshots had the same size.
- First suspect, not proved: WebKit suspends animations in a window macOS reports as covered, so `shown()` and `still()`
  in e2e/specs/library.e2e.ts never see an animation end.
- Not checked: whether it also happens on main without T-107's change.
- src-tauri/tauri.e2e.conf.json may not exist; correct the paths before starting if the fix belongs elsewhere.

## Log
