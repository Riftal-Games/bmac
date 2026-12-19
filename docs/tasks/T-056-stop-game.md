---
id: T-056
title: Stop a game bmac started, killing it when it does not quit
milestone: M1
area: backend
status: done
depends_on: [T-055]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-core/Cargo.toml
  - crates/launcher-cli/src/**
  - crates/launcher-cli/Cargo.toml
  - crates/launcher-cli/tests/launch.rs
  - Cargo.toml
  - Cargo.lock
---

## Goal
launcher-core returns a handle for a started game. Stopping through it ends the client within 10 seconds, even when
the client hangs. Its exit is reported as one of quit, stopped, incompatible or crashed.

## Acceptance
- [ ] `cargo test -p launcher-core launch::` passes, with stand-in children (small scripts in the test). One quits
      on SIGTERM. One ignores SIGTERM and is killed after the grace period (the test sets a short one). Exit 0 is
      `quit`, exit 51 is `incompatible`, a signal or another code is `crashed`, and a stop is `stopped`.
- [ ] `bmac launch <id>` stops the game through the same path on SIGINT or SIGTERM. It exits only once the client is
      gone: 0 for quit or stopped, non-zero with one line naming the outcome otherwise. A crates/launcher-cli test
      checks this with a stand-in client.
- [ ] Live, run by the main session: `kill <pid of bmac launch>` on a running 1.26.71.1 game. Within 10 s
      `pgrep -f game-app.noindex` prints nothing. Cmd+Q in the game ends `bmac launch` with exit 0.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Log capture (T-057), one game at a time (T-058), a start deadline for a client that hangs before its window
  (ADR-010 follow-up 3; Stop covers it for now).

## Context
- rustix (workspace, `process` feature) sends SIGTERM and SIGKILL without unsafe code. Catching SIGINT and SIGTERM in
  the CLI needs a crate such as `signal-hook`. Name any new crate and its licence in your report, so the main
  session can add it to ADR-005's licence review list (STATUS.md).
- Exit 51 means `libminecraftpe.so` did not load (client-cli.md, "Exit codes"). ADR-010: a failed start on this core
  can hang at 100% CPU instead of exiting, which is why the kill fallback exists.
- 10 s grace: bedrock-mc carries a 30 s quit watchdog. 10 s is enough for upstream's client to save and quit, and
  the constant should say so.

## Log

## Result
Merged ab59f57 (2026-12-19), full gate PASS. `Game` runs the client in its own process group; stop sends SIGTERM
to the group, SIGKILL after 10 s, then SIGKILL to any leftovers; dropping the handle leaves the game running.
`bmac launch` stops the game on SIGINT/SIGTERM and exits 0 for quit or stopped. Live (main session): SIGTERM to
`bmac launch` on 1.26.71.1 ended the game after 10.0 s with "bmac: stopping the game" and exit 0; Cmd+Q in the game
gave exit 0. The real client ignores SIGTERM, so Stop is always a kill: T-071.
