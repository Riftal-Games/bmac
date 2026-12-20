---
id: T-099
title: Write the left-behind test's pid file only once its exit trap is set
milestone: M3b
area: backend
status: in_progress
depends_on: [T-097]
e2e: false
paths:
  - crates/launcher-core/src/launch/game/tests.rs
---

## Goal
`a_stop_kills_what_the_client_left_behind_when_it_quit` no longer fails under load.

## Acceptance
- [ ] The stand-in script sets `trap 'exit 0' TERM` before it writes the child's pid file, so the test's stop can't
      land while TERM is still ignored. The child still starts under `trap '' TERM`, so it is still left behind.
- [ ] The test passes 50 runs in a row in release under load (`yes > /dev/null` on every core; paste the count and how
      the load was made; stop exactly the load you started).
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-097's review: 1 failure in 50 under load, 5.04 s, the stop fell through to the grace-period kill. The script
  writes `child-pid` before `trap 'exit 0' TERM`; a TERM in that gap is ignored. The test waits for that file.

## Log
