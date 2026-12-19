---
id: T-059
title: Report whether a profile's game can start, checking the launch files by hash
milestone: M1
area: backend
status: done
depends_on: [T-058]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/launch.rs
  - docs/upstream/client-cli.md
---

## Goal
`launch::check(data_dir, profile)` tells, without starting anything, whether the profile's game can start, or the one
reason it cannot. The app's Play button uses that answer, and `bmac launch` runs the same check before starting.

## Acceptance
- [ ] `check` returns one of: ready, no version, version not installed, no recipe for the version, engine not built,
      launch file missing, launch file not the expected build, or another profile playing (with its id). Missing and
      wrong files are named by role (graphics, compatibility mod, PlayFab, libmaesdk from 1.26.0.2), never by path.
      Tests for each answer use temp folders and a recipe whose hashes match small fixture files.
- [ ] The 1.26.71.1 recipe holds the sha256 of each `mvk-angle` file, of PlayFab 1.9.5's
      `libPlayFabMultiplayer.so` and of 1.26.0.2's `libmaesdk.so`. Each constant cites its doc. The mod is built
      from source and has no fixed hash, so it is checked for presence and an arm64 ELF header only.
- [ ] `bmac launch <id> --check` prints `ready` and exits 0, or prints the reason and exits non-zero. `bmac launch`
      refuses with the same reason before starting. crates/launcher-cli tests cover both.
- [ ] Live, run by the main session: on the 1.26.71.1 profile `--check` prints `ready`. With the PlayFab file
      renamed it prints the PlayFab reason. Restore the file afterwards.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Fetching or building any launch file (S-15 follow-ups). A per-release symbol check (ADR-013 follow-up 7). Recipes
  for other versions.

## Context
- Hashes: docs/upstream/latest-release.md ("The MoltenVK set") and latest-release-run.md ("Downloads"; the PlayFab
  1.9.5 library row and the 1.26.0.2 `libmaesdk.so` row). ADR-011: the wrong PlayFab crashes without a clear error,
  so the hash check is worth its cost.
- The other profile playing comes from T-058's record. Reuse T-055's refusals rather than writing a second list.
- Record the recipe's file list and hashes in client-cli.md, near "Graphics libraries for game 1.26.10+".

## Log
- 2026-12-19 Main session, live on the real data folder: with PlayFab renamed, `bmac launch p2 --check` printed
  "a launch file is missing: PlayFab (libPlayFabMultiplayer.so); see docs/manual/M1-launch-files.md", exit 1;
  restored, it printed `ready`, exit 0.

## Result
Merged 1cdf593 (2026-12-19), full gate PASS. `launch::check(data_dir, engine_dir, id)` returns the `Launch` or one
reason: a running game first, then no version, not installed, no recipe, engine not built, a launch file missing,
the wrong build (size, then sha256), an unchecked graphics folder in the engine. Refusals name the file by role and
name, never a path. `bmac launch <id> --check` prints `ready` or the reason. Debug-only `BMAC_LAUNCH_HASHES` lets
tests use fixtures. Live: see Log. Note for T-062: map `BadRunningRecord`, `LinkedRunningRecord` and `Write` to an
error kind without their text (it holds paths).
