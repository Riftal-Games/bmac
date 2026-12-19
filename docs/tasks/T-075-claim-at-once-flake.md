---
id: T-075
title: Stop the claim-release tests flaking under parallel tests
milestone: M1
area: backend
status: done
depends_on: [T-074]
e2e: false
paths:
  - crates/launcher-core/src/launch/tests.rs
---

## Goal
`a_game_that_fails_to_start_ends_begin_after_the_log_and_releases_the_claim` failed in the T-065 merge gate with
"the claim is still held" (tests.rs:1532, `claim_at_once`). The likely cause is the one T-061 fixed in
running/tests.rs: another test thread forks while the lock fd is open, and the child holds a copy of it until its
exec closes it. `claim_at_once` panics on the first "must wait".

## Acceptance
- [ ] `claim_at_once` retries for a short bounded time (e.g. 50 tries, 20 ms apart) before it panics; it still
      fails a test whose claim really leaks, and never hangs.
- [ ] A test shows a held claim still makes `claim_at_once` panic.
- [ ] `cargo test -p launcher-core --lib launch::` passes 20 times in a row (paste the loop's tail).
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-061 Result (the same fix for `a_claim_that_must_wait_says_so_once_then_takes_the_lock`); T-074 Result.

## Log

- 2026-12-19 Also failed: `claiming_at_once_fails_instead_of_waiting_while_the_claim_is_held` (after `drop(held)`,
  the release-mode run). Same cause.

## Result
Merged (2026-12-19), full gate PASS. `claim_at_once` retries up to 50 times, 20 ms apart, unwinding out of
`claim_waiting` before it blocks, then panics "the claim is still held". New test: a claim released 100 ms later is
taken. 20 debug runs and 1 release run of `launch::` passed.
