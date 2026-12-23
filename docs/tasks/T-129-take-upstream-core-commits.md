---
id: T-129
title: Take upstream's launcher library commits that prepare for Minecraft 1.27
milestone: M1
area: core
status: done
depends_on: [S-17]
e2e: false
paths:
  - (mcpelauncher-core repo) the files of the commits ADR-017 takes
  - (mcpelauncher-linker repo) the files of the commits ADR-017 takes
  - (bmac-core repo) the two pins, README.md
  - core.lock
  - docs/upstream/**
---

## Goal
bmac's engine carries the mcpelauncher-core and mcpelauncher-linker commits ADR-017 marks "take", still playing
1.26.71.1.

## Acceptance
- [ ] Each taken commit is one commit on that repository's `bmac` branch naming its upstream hash, with a row in
      docs/upstream/patches.md.
- [ ] `core.lock` pins the new bmac-core commit, and `just core` builds it from a clean cache folder.
- [ ] `BMAC_SMOKE_PROFILE=<id> scripts/smoke-launch.sh` passes on 1.26.71.1 in a test data folder, and a
      world loads.
- [ ] A deliberate crash of the client (`kill -SEGV <pid>`) still ends the process and writes `Signal 11 received` to
      its log.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- mcpelauncher-client (T-128). libc-shim, whose bmac pin is already ahead of upstream's.

## Context
- If ADR-017 takes none of these commits, the main session closes this task.
- Real launches: a debug build with `BMAC_DATA_DIR` set to a test data folder (absolute path of at most 63 bytes) that
  holds copies (`cp -cR`) of the real `versions/1.26.71.1` and `launch-files` and its own profile, never the real data
  folder. `scripts/smoke-launch.sh` uses the real one unless `BMAC_DATA_DIR` is set.
- `crash_handler.cpp` holds the 1.26.70 fault repair that 1.26.71.1 needs to start (`handle_fault`), and
  `minecraft_utils.cpp` holds bmac's `webrtc::` names (`bc95ecb`).
- The crash summary (S-19, T-143) reads the lines `crash_handler.cpp` prints. If a taken commit changes them, say so
  in the report.
- A launch from a test data folder repoints a link in the shared engine cache (`link_angle`). Do not run one while a
  game runs from the real data folder, or set `BMAC_CORE_CACHE` to a scratch copy of the engine.
- ADR-017 takes `6a5eccf0`, `b6ae1d93` and `4fc11a6b` of mcpelauncher-core, and nothing of mcpelauncher-linker.
- T-128 pinned bmac-core 8e235c1; start from that pin.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS. Three upstream core commits taken, engine 04160fe. On macOS arm64 the only change is that the start-up repair now runs for SIGSEGV alone; object files compared before and after. Smoke launch, world load and crash check on 1.26.71.1.
