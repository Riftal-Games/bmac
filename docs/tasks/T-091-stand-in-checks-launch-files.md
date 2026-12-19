---
id: T-091
title: Check a recipe's launch files with the stand-in client when asked
milestone: M3b
area: backend
status: in_progress
depends_on: [T-085]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-cli/tests/launch.rs
  - docs/upstream/client-cli.md
---

## Goal
In a debug build, a launch with the stand-in client can also check the version's launch files, so E2E specs see
`files_missing` and then `ready` as a player would.

## Acceptance
- [ ] Debug builds only: with `BMAC_GAME_CLIENT` set and `BMAC_STAND_IN_CHECKS_FILES=1`, the stand-in's plan runs
      the recipe's file check (missing, wrong build, stray patches) for a version with a recipe; the engine is still
      not looked at. Without the variable nothing changes. Tests in launch::.
- [ ] `bmac launch <id> --check` with the stand-in, the variable and PlayFab missing prints the PlayFab reason and
      exits 1. CLI test.
- [ ] A release build ignores the variable (the `ALLOW_OVERRIDE` pattern, with a test as for the other overrides).
- [ ] client-cli.md documents the variable beside `BMAC_GAME_CLIENT`. `scripts/gate.sh fast` passes, and
      `e2e/specs/play.e2e.ts` is untouched.

## Out of scope
- Setting the variable in wdio (T-093).

## Context
- launch/mod.rs: `plan_stand_in` asks only for an installed version today (T-061), which is why play.e2e.ts runs
  with an empty launch-files folder.
- `BMAC_LAUNCH_HASHES` already lets fixture files pass the hash check.

## Log
