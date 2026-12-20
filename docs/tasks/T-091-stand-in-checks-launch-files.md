---
id: T-091
title: Check a recipe's launch files with the stand-in client when asked
milestone: M3b
area: backend
status: done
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
- [x] Debug builds only: with `BMAC_GAME_CLIENT` set and `BMAC_STAND_IN_CHECKS_FILES=1`, the stand-in's plan runs
      the recipe's file check (missing, wrong build, stray patches) for a version with a recipe; the engine is still
      not looked at. Without the variable nothing changes. Tests in launch::.
- [x] `bmac launch <id> --check` with the stand-in, the variable and PlayFab missing prints the PlayFab reason and
      exits 1. CLI test.
- [x] A release build ignores the variable (the `ALLOW_OVERRIDE` pattern, with a test as for the other overrides).
- [x] client-cli.md documents the variable beside `BMAC_GAME_CLIENT`. `scripts/gate.sh fast` passes, and
      `e2e/specs/play.e2e.ts` is untouched.

## Out of scope
- Setting the variable in wdio (T-093).

## Context
- launch/mod.rs: `plan_stand_in` asks only for an installed version today (T-061), which is why play.e2e.ts runs
  with an empty launch-files folder.
- `BMAC_LAUNCH_HASHES` already lets fixture files pass the hash check.

## Log
- 2026-12-21 Builder: `plan_stand_in` runs the shared `check_launch_files` (missing, wrong build, stray patches) for a
  version with a recipe when `BMAC_STAND_IN_CHECKS_FILES=1`; the engine is not looked at. `launch::stand_in()` is now
  private. Review PASS; fixes: the client is checked before the recipes load (a bad `BMAC_LAUNCH_HASHES` no longer
  hides a bad client), and a test comment rewrapped.
- Reviewer note for T-093: the stand-in's run folder does not link the 1.26.0.2 libmaesdk substitute; that does not
  matter because `files_missing`/`ready` are decided before the run folder is made. Once wdio sets the variable,
  play.e2e.ts sees `files_missing` for a recipe version unless the launch files are fetched first.

## Result
Merged 8d1478b (2026-12-21), full gate PASS (smoke launch skipped: no `BMAC_SMOKE_PROFILE`). With `BMAC_GAME_CLIENT`
and `BMAC_STAND_IN_CHECKS_FILES=1`, a debug build's launch check refuses missing or wrong launch files with the same
text as a real launch; only the value `1` turns it on; release builds ignore both variables (release test).
