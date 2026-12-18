---
id: S-12
title: Load 1.26.71.1's own protected libraries and reach a loaded world (ADR-012)
milestone: M1
area: core
status: done
depends_on: [S-11]
e2e: false
paths:
  - docs/decisions/ADR-012-own-protected-libraries.md
  - docs/upstream/own-protected-libraries.md
---

## Goal
S-11 reached 1.26.71.1's start screen, but only by swapping in an older release's `libmaesdk.so`, and creating a
world fails. libminecraftpe's PairIP start-up already runs correctly under the core. Make the game's own
`libmaesdk.so` (and, if possible, its own `libPlayFabMultiplayer.so`) load the same way, with nothing borrowed from
another release, and reach a loaded world.

## Acceptance
- [ ] Why the game's own `libmaesdk.so` leaves imports unfilled under the core (S-10: 188), traced: what PairIP's
      program asks the system for (dlsym/dlopen targets, JNI calls, syscalls, files) and what the core answers.
- [ ] The missing pieces provided in a scratch bmac-core build, as an Android device would provide them; the game's
      own libraries load; the log shows `OpenGL ES 3.1`.
- [ ] Screenshots (main session, Deskward): start screen, the notice check, a world created and loaded.
- [ ] ADR-012: each core change as a task-sized item, what to recheck per release, and whether the S-11 mod and
      substitute libraries are still needed.
- [ ] `git diff --stat main...HEAD` lists only files in `paths`.

## Rules for this spike
- Make the protection run as designed: provide what it asks the system for, as Android does. Never patch out, fake
  or skip a licence or integrity check's result, and never alter what the protection decides. If the only way
  forward would be that, stop and report.
- Every game file comes from bmac's download with Nasir's account. No other downloads without asking the main
  session. Never download or run prebuilt third-party binaries.
- No sign-ins, no credentials. Scratch only; nothing into the repo or bmac-core; prose, not code, in the docs.
- Screenshots: leave the run at the start screen, report the pid, and stop; the main session holds Deskward.

## Context
- ADR-010, ADR-011 and their upstream docs; S-10 and S-11 scratch (builds incl. `up-fix`, mod build, run logs).

## Log
- 2026-12-18 Nasir: the latest release is the top priority; do what it takes within the rules above.
- 2026-12-18 core-builder (Fable 5.2): PairIP's ExecuteProgram runs for the game's own libmaesdk/PlayFab but writes
  none of the withheld imports (188/134); it needs PairIP's managed-runtime start-up (an Android runtime) and then
  its device/APK integrity gate, which can't be met on a Mac without defeating it. Stopped per the rules. Real
  HWCAP values and libpairipcore's JNI_OnLoad recorded as faithful core follow-ups; S-11's substitutes still needed.
- 2026-12-18 merged as 2f1052f via task-finish (full gate PASS).
