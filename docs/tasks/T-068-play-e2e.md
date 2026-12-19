---
id: T-068
title: Drive Play, the log and Stop end to end with the stand-in client
milestone: M1
area: infra
status: done
depends_on: [T-066]
e2e: true
paths:
  - e2e/specs/**
  - e2e/wdio.conf.ts
---

## Goal
One E2E spec presses Play on a profile, sees the stand-in game's log behind Details, presses Stop, and sees Play
again, all in the real app.

## Acceptance
- [ ] wdio.conf.ts builds `examples/fake_game` (T-061) and passes `BMAC_GAME_CLIENT` to the app.
      `e2e/specs/play.e2e.ts` runs while the mock account is signed in and the newest mock version is installed
      (after google-download.e2e.ts, or it signs in and downloads itself).
- [ ] Play becomes Stop. Expanding Details shows `Loaded Minecraft library`. Stop brings Play back. Then no
      `fake_game` process is left (`pgrep`), and `game-running.json` is gone from the data folder.
- [ ] With `FAKE_GAME_EXIT=1` for a second launch, the header shows "The game closed unexpectedly", and its Details
      action shows the log.
- [ ] The spec checks that no request went to another host, as google-download does. `BMAC_WDIO_PORT=4495
      scripts/gate.sh full` passes. With `BMAC_SCREENSHOTS=1`, screenshots of Play, Stop with Details open and the
      crash line are saved under e2e/screenshots (not committed).

## Out of scope
- The real game (T-067's smoke launch covers it).

## Context
- wdio starts the app again for each spec file, against one data folder and one mock. T-048's library spec signs
  out at its end, so order the specs, or sign in within this one.
- Radix opens menus and tooltips on pointer events. Use the keyboard where a click does not open them (T-048).

## Log
- 2026-12-19 T-061: `fake_game` catches SIGTERM only after printing its first two lines (`Loaded Minecraft library`
  and the GL line); wait for them before sending a stop, or it ends by the signal instead of exit 0.
- 2026-12-19 First full run: every Play/log/Stop/crash step passes, but Play stays greyed after picking a version in the header (race in T-065). Fixed in T-076; then drop the reload fallback here.

## Result
Merged d19d055 (2026-12-19), full gate PASS (play.e2e.ts 8 passing). wdio builds fake_game and a small compiled
wrapper that runs it with FAKE_GAME_EXIT=1; the app's BMAC_GAME_CLIENT is a link the spec swaps atomically between
them. The spec picks 1.26.71.1, presses Play, sees Stop and "· Playing", opens Details with the stand-in's lines,
presses Stop, and checks no process of the run and no game-running.json remain; then the crash line and its Details;
and that nothing went to another host. Found the version-save race fixed in T-076; strict after that (gate plus 3
repeats). Untested: a crash by signal, a failed Stop, a second profile's "Minecraft is already running".
