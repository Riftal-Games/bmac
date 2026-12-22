---
id: T-126
title: Keep the E2E download test from missing the "Other files" label
milestone: M5
area: infra
status: in_progress
depends_on: [T-123]
e2e: false
paths:
  - e2e/**
  - crates/launcher-core/examples/**
---

## Goal
The google-download spec checks both of the download card's labels every time, however fast the mock's download ends.

## Acceptance
- [ ] The cause is shown, not guessed. "finishes the download, launch files included, and turns it into Play" fails now
      and then because the labels seen hold only "Game": reproduce it on purpose, and say whether the page never got the
      second phase, never drew it, or the recorder missed it.
- [ ] The test no longer depends on how fast the mock sends the launch files, for example by the mock holding them until
      the spec has seen the label. It still fails if the app never shows "Other files". Show that.
- [ ] If the app itself drops the phase, stop and report instead of changing the test.
- [ ] The google-download spec passes 10 runs in a row, and so does the way of reproducing it from the first item.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Longer timeouts, retries or a looser check as the fix. Changes to the app.

## Context
- Seen twice in five runs while T-116 was built, on 2026-12-22, with the Mac busy. Not seen in the full gates before.
- The spec says itself that the mock's download can end within a frame or two.

## Log
