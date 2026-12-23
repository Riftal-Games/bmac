---
id: S-17
title: Decide which upstream engine commits bmac takes before Minecraft 1.27 (ADR-017)
milestone: M1
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-017-*.md
---

## Goal
ADR-017 says which upstream engine commits bmac takes before 1.27 is released, based on a scratch build that still
plays 1.26.71.1. Time box: one sitting. No product code.

## Acceptance
- [ ] ADR-017 has a row per upstream commit bmac's engine lacks (list in Context): what it changes, whether 1.26.71.1
      reaches that code, whether it conflicts with a change in docs/upstream/patches.md, and take, skip or wait.
- [ ] The upstream difference in mcpelauncher-linker, which is not known yet, is read from local clones and gets
      its rows too.
- [ ] A scratch build with every "take" commit passes the smoke launch on 1.26.71.1 in a test data folder (output
      pasted), and one check in the running game per commit that claims a visible effect, scrolling included.
- [ ] ADR-017 ends with what stays unknown until a 1.27 game file is on disk, and the questions for Nasir.
      `git diff --stat main...HEAD` lists only the ADR.

## Out of scope
- The steps for adding a release (T-156). Pushing to any engine repository (T-128, T-129). A 1.27 recipe. Older game
  versions.
- Downloading a 1.27 beta: it needs Nasir's Google account and perhaps Play beta enrolment, so it is his call.

## Context
- 2026-12-23: the newest release is 1.26.71.1, which bmac plays. Only the betas 1.27.0.20 and 1.27.0.22 are ahead.
- mcpelauncher-client: Riftal-Games `bmac` lacks 4 commits of minecraft-linux `master`: `ea81cad4` "add
  doRequestAsync shim for 27.0 beta", `74a53e84` "smother scrolling in gameactivity builds", `08d61112` "Add
  versionsguard to modern textinput", `c96e2b86` "fix compile". They touch `src/jni/` (jni_descriptors, jni_support,
  lib_http_client, main_activity) and `src/window_callbacks`. bmac changed jni_descriptors, jni_support, main_activity
  and window_callbacks as well, so expect conflicts.
- bmac-core `ng` lacks `961461ed` ("Branch Sync", 2026-12-21) of minecraft-linux/mcpelauncher-manifest, which moves
  the libc-shim, mcpelauncher-client, mcpelauncher-core and mcpelauncher-linker pins. bmac's libc-shim pin is already
  ahead of it.
- mcpelauncher-core: upstream added `6a5eccf0`, `b6ae1d93` and `4fc11a6b` (`crash_handler.cpp`,
  `minecraft_utils.cpp`). bmac's `bc95ecb` touches `minecraft_utils.cpp`.
- Build steps: core-build.md. Clones and builds go in the session scratch area, never in the shared engine cache;
  `BMAC_CORE_CACHE` points a debug `bmac` at the scratch build.
- Real launches: a debug build with `BMAC_DATA_DIR` set to a test data folder (absolute path of at most 63 bytes) that
  holds copies (`cp -cR`) of the real `versions/1.26.71.1` and `launch-files` and its own profile, never the real data
  folder. `scripts/smoke-launch.sh` uses the real one unless `BMAC_DATA_DIR` is set.
- Answered (Nasir, 2026-12-23): no 1.27 beta download; wait for the release.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, no blocking findings; two sentences corrected. ADR-017 takes three client and three core commits now, holds the scrolling commit for a check with real hardware, and skips the linker commit. Full gate PASS.
