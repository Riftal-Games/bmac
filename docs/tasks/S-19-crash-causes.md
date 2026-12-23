---
id: S-19
title: Find which crash causes bmac can tell from a game's exit and log (ADR-019)
milestone: M5
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-019-*.md
---

## Goal
ADR-019 lists the crash causes bmac can recognise for certain, with the player's next step for each. Time box: one
sitting. No product code.

## Acceptance
- [ ] A row per cause: the exit code or signal, the exact log line or its place relative to `Loaded Minecraft
      library`, where that line is printed (file and function), and a real or provoked log excerpt with paths, names
      and ids removed.
- [ ] At least these are provoked on 1.26.71.1 in a test data folder, or shown not to be possible: a launch file
      removed after the check, a data folder that cannot be written, a damaged world, `kill -SEGV`, `kill -ABRT` and
      `kill -9`.
- [ ] Each cause has the one line the player would read, which says what to do. A cause with no action for the player
      is merged into the general line, and the ADR says so.
- [ ] A rule for what wins when several match, and what a cause must never be guessed from.
- [ ] The ADR ends with the list T-143 builds. `git diff --stat main...HEAD` lists only the ADR.

## Out of scope
- Fixing any crash found. Sending crash reports anywhere. Older game versions.

## Context
- The client catches SIGSEGV, SIGABRT, SIGFPE, SIGBUS and SIGILL, prints `Signal <n> received` and a backtrace, then
  exits with code `<n>` (`src/crash_handler.cpp` in mcpelauncher-core). So most real crashes reach bmac as
  `Crash::Code(11)` or `Crash::Code(6)`, not `Crash::Signal`.
- `terminating` followed by `Signal 6 received` is an uncaught exception; examples in device-support.md.
- Exit code 51 is already its own outcome with its own line (`Incompatible`). Exit codes: client-cli.md.
- Real launches: a debug build with `BMAC_DATA_DIR` set to a test data folder (absolute path of at most 63 bytes) that
  holds copies (`cp -cR`) of the real `versions/1.26.71.1` and `launch-files` and a throwaway profile and world, never
  the real data folder: this spike damages worlds and removes launch files.
- Kept logs are in `<data dir>/logs/<profile id>/` (10 per profile). Use only logs from a test data folder; a
  player's logs can hold names and server addresses, so paste nothing from them.
- Today's line: `gameEndLines.crashed` in ui/src/library/profileText.ts, with the raw log behind Details.
- A launch from a test data folder repoints a link in the shared engine cache (`link_angle`). Do not run one while a
  game runs from the real data folder, or set `BMAC_CORE_CACHE` to a scratch copy of the engine.

## Log

Build (Opus 5.6), review (Fable 5.2): FAIL, then PASS. ADR-019 names one cause, damaged or missing game files; two others were dropped because their evidence could mislead a player. Full gate PASS.
