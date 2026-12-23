---
id: T-128
title: Take upstream's client commits that prepare for Minecraft 1.27
milestone: M1
area: core
status: done
depends_on: [S-17]
e2e: false
paths:
  - (mcpelauncher-client repo) the files of the commits ADR-017 takes
  - (bmac-core repo) the mcpelauncher-client pin, README.md
  - core.lock
  - docs/upstream/**
---

## Goal
bmac's engine carries the mcpelauncher-client commits ADR-017 marks "take", still playing 1.26.71.1.

## Acceptance
- [ ] Each taken commit is one commit on the client's `bmac` branch naming its upstream hash. A conflict keeps bmac's
      change; docs/upstream/patches.md has a row per commit and says how each conflict was settled.
- [ ] `core.lock` pins the new bmac-core commit, and `just core` builds it from a clean cache folder.
- [ ] `BMAC_SMOKE_PROFILE=<id> scripts/smoke-launch.sh` passes on 1.26.71.1 in a test data folder.
- [ ] On 1.26.71.1 a world loads, typing in the chat box works, the mouse wheel moves a list one step per notch, and
      Stop still saves (one line of evidence each).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- mcpelauncher-core and mcpelauncher-linker (T-129). Commits ADR-017 skips. Sending anything upstream.

## Context
- ADR-017 for the list. If it takes none of the client's commits, the main session closes this task.
- bmac's own changes to protect are in patches.md: the exit handling in `jni_support.cpp` (T-071), the saving window
  close in `window_callbacks.cpp` (T-072), `getTotalSpace` in the descriptors.
- Engine repositories and how to change them: core-build.md, "Engine repositories".
- Real launches: a debug build with `BMAC_DATA_DIR` set to a test data folder (absolute path of at most 63 bytes) that
  holds copies (`cp -cR`) of the real `versions/1.26.71.1` and `launch-files` and its own profile, never the real data
  folder. `scripts/smoke-launch.sh` uses the real one unless `BMAC_DATA_DIR` is set.
- A launch from a test data folder repoints a link in the shared engine cache (`link_angle`). Do not run one while a
  game runs from the real data folder, or set `BMAC_CORE_CACHE` to a scratch copy of the engine.
- ADR-017 takes `ea81cad4`, `08d61112` and only the `main_activity.cpp` part of `c96e2b86`. `74a53e84` (scrolling)
  waits, which makes one line of `c96e2b86` conflict: keep bmac's code there.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS. Three upstream client commits taken, engine 8e235c1. World load, chat, wheel and save checked on 1.26.71.1 with synthetic input. Text sent right after opening chat with T is dropped until the box is clicked, on the old engine too; not checked with a real keyboard. Full gate PASS.
