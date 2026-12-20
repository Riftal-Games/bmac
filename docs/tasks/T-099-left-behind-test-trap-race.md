---
id: T-099
title: Write the left-behind test's pid file only once its exit trap is set
milestone: M3b
area: backend
status: done
depends_on: [T-097]
e2e: false
paths:
  - crates/launcher-core/src/launch/game/tests.rs
---

## Goal
`a_stop_kills_what_the_client_left_behind_when_it_quit` no longer fails under load.

## Acceptance
- [x] The stand-in script sets `trap 'exit 0' TERM` before it writes the child's pid file, so the test's stop can't
      land while TERM is still ignored. The child still starts under `trap '' TERM`, so it is still left behind.
- [x] The test passes 50 runs in a row in release under load (`yes > /dev/null` on every core; paste the count and how
      the load was made; stop exactly the load you started).
- [x] `scripts/gate.sh fast` passes.

## Context
- T-097's review: 1 failure in 50 under load, 5.04 s, the stop fell through to the grace-period kill. The script
  writes `child-pid` before `trap 'exit 0' TERM`; a TERM in that gap is ignored. The test waits for that file.

## Log
- 2026-12-21 Builder: 300 loaded runs before the fix all passed; a throwaway 0.3 s pause between the pid write and the
  exit trap failed at 5.05 s (the grace-period kill), and the same pause after the reordered trap passed in 0.36 s.
  50/50 under 12 `yes` loads after the fix. One-line reorder plus a comment; reviewed by the main session from the
  diff.

## Result
Merged c636cbb (2026-12-21), full gate PASS. The left-behind test sets its exit trap before it writes the pid file.
