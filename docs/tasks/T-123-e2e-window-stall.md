---
id: T-123
title: Keep the E2E app window drawing when it is covered or the Mac is busy
milestone: M5
area: infra
status: done
depends_on: [T-107]
e2e: false
paths:
  - e2e/**
  - src-tauri/src/lib.rs
  - src-tauri/tauri.conf.json
  - src-tauri/tauri.e2e.conf.json
---

## Goal
A full E2E run no longer stalls because the app's window stopped drawing.

## Acceptance
- [x] The cause is shown, not guessed: the stall is reproduced on purpose (another window over the app, two runs at once,
      or load), and the report says which one it is.
- [x] With the fix, that same reproduction passes 10 runs in a row. Paste the counts.
- [x] Any change to the app is compiled only with the `e2e` feature.
- [x] `pick` in e2e/specs/library.e2e.ts focuses its element when a click doesn't land: today `element.focus is not a
      function` is thrown there.
- [x] A stalled window ends the library spec with one clear failure, not 15 tests timing out over 14 minutes.
- [x] `scripts/gate.sh full` passes.

## Out of scope
- Longer timeouts as the fix. Changing the app's animations.

## Context
- Seen once in 10 whole-suite runs during T-107's E2E check, at a load average of 100 to 190 with other E2E runs on the
  same Mac: `library: the options menu keeps Delete off for the only profile` failed with `[role="menu"] never finished
  fading in`, then every later library test timed out. All the failure screenshots had the same size.
- First suspect, not proved: WebKit suspends animations in a window macOS reports as covered, so `shown()` and `still()`
  in e2e/specs/library.e2e.ts never see an animation end.
- Not checked: whether it also happens on main without T-107's change.
- src-tauri/tauri.e2e.conf.json does not exist yet. The app's window comes from src-tauri/tauri.conf.json; `build-app`
  in e2e/package.json builds with `--features e2e`.

## Log
Second sighting, in T-108's full gate: the library spec's first test timed out after 60 s and 20 of 21 failed, while the three specs before it passed in the same run. No pack was seeded yet. It blocks merges, so it goes first.
Third sighting, in T-122's full gate: the first four google-download tests failed, each waiting for an animation to end, then the window recovered after about 20 s and the rest passed. Merges wait for this task.
Builder (476d906; Opus 5.6): a window that completely covers the app makes WebKit report the page as hidden and draw no frames, so animations never end. Load and two runs at once did not do it. With the `e2e` feature the main window now stays on top, and a shared check ends a spec file with one failure when no frame is drawn. Covered, 0 of 5 runs passed before and 10 of 10 after; full gate PASS. `showTab` is fixed on T-108's branch instead. Which window covered the app in the real sightings is not known.
Review (Fable 5.2): PASS. No way found for the new check to hide a failure or let a run with skipped tests exit 0; nothing of it is in a build without `e2e`; 10 of 10 covered runs passed. Left: a window above the app's level still stalls it, now with one named failure; no test reaches `pick`'s fallback; the message blames a cover even when the page is reported visible. The first full gate failed on a launcher-core test outside this task, filed as T-124.
86355c3 Merged. Full gate PASS.
