---
id: T-126
title: Keep the E2E download test from missing the "Other files" label
milestone: M5
area: infra
status: done
depends_on: [T-123]
e2e: false
paths:
  - e2e/**
  - crates/launcher-core/examples/**
---

## Goal
The google-download spec checks both of the download card's labels every time, however fast the mock's download ends.

## Acceptance
- [x] The cause is shown, not guessed. "finishes the download, launch files included, and turns it into Play" fails now
      and then because the labels seen hold only "Game": reproduce it on purpose, and say whether the page never got the
      second phase, never drew it, or the recorder missed it.
- [x] The test no longer depends on how fast the mock sends the launch files, for example by the mock holding them until
      the spec has seen the label. It still fails if the app never shows "Other files". Show that.
- [x] If the app itself drops the phase, stop and report instead of changing the test.
- [x] The google-download spec passes 10 runs in a row, and so does the way of reproducing it from the first item.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Longer timeouts, retries or a looser check as the fix. Changes to the app.

## Context
- Seen twice in five runs while T-116 was built, on 2026-12-22, with the Mac busy. Not seen in the full gates before.
- The spec says itself that the mock's download can end within a frame or two.

## Log
Builder (724e491; Opus 5.6): with the mock, the launch-files phase lasts 40 to 160 ms. When the page falls behind for that long, the progress events and `finished` arrive together and React draws only the last state. Every event arrived in order, so the main session agrees the app is not at fault. The mock can now hold a file until the test has seen the label, and the spec needs exactly "Game" then "Other files". Stalling the page on purpose failed the old spec (1 of 5 and 0 of 5 passed); the new one passed 10 of 10, also with the stall. The failure never came by itself in 31 traced runs, so what delayed the page in the real sightings is not known.
Review (Fable 5.2): PASS; the cause is the test's. With the page blocked for 800 ms after "Game", the old spec passed 0 of 5 and the new one 10 of 10; unmodified, the new one passed 11 of 11 and the full suite passed. It still fails when the label never shows, is wrong, or "Game" is skipped. Two notes go back to the builder: release the held files in an `after` hook, and release the game file at the end of the first download test.
Builder's changes (3401ce6): an `after` hook releases both files, and "starts the download" releases the game file when it ends, also on a failure. The spec passed 5 of 5, and 5 of 5 with the stall; with a deliberate failure, and with the next test skipped, the play and library specs still passed; the full suite passed. The main session read the diff.
How the stall works: the spec wraps the page's Tauri channel callback and, on the `planned` or `extracting` event, keeps the page's main thread busy for 1 s while the download goes on in the app's process. The events queue up and arrive back to back, so React draws only the last state. The stalled spec is not in the repo.
9dcaf89 Merged. Full gate PASS.
