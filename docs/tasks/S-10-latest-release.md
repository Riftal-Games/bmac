---
id: S-10
title: Run the latest game release on bmac-core with OpenGL ES 3.1 (ADR-010)
milestone: M1
area: core
status: done
depends_on: [S-8, S-9]
e2e: false
paths:
  - docs/decisions/ADR-010-latest-release.md
  - docs/upstream/latest-release.md
---

## Goal
Nasir, 2026-12-18: the priority is the latest Minecraft releases; versions older than that are not worth effort.
Prove the newest release Google Play serves (1.26.x) starts from bmac's own download, renders with OpenGL ES 3.1
through ANGLE on Vulkan over MoltenVK, loads a world, and shows no unsupported-device notice. Then list exactly
what bmac must change to support it, as tasks.

## Acceptance
- [ ] The newest release is downloaded with the `bmac` CLI into bmac's versions folder. ADR-010 records the version,
      size, and whether the download keeps what the client needs for 1.26.10+ (`AndroidManifest.xml` in the game
      folder; `docs/upstream/client-cli.md` "Graphics libraries for game 1.26.10+").
- [ ] A bmac-core build starts it from the terminal with the MoltenVK set: the log shows `OpenGL ES 3.1`, the build
      commit, the launch command (no personal paths) and the env it needed. If the pinned commit (fb58aa2) can't, the
      ADR names the upstream commit that can and what changes between them.
- [ ] Screenshots (main session, Deskward): main menu with the version, the unsupported-device check after the
      sign-in prompt is closed with "Maybe later", and a new world loaded.
- [ ] ADR-010 lists the follow-up work as task-sized items: e.g. bmac-core pin, `compat.rs` supported range,
      fetching or building `mvk-angle`, the download keeping the manifest, launch env for M1, ADR-009's fate.
- [ ] `git diff --stat main...HEAD` lists only files in `paths`.

## Out of scope
- Product code, bmac-core commits, packaging ANGLE or MoltenVK into the app (follow-up tasks).
- Signing in to Microsoft/Xbox in the game.

## Context
- S-8/ADR-001: 1.21.72.01 runs on bmac-core fb58aa2 with ANGLE Metal (ES 3.0). S-9/ADR-009: the notice comes from
  the GL version prefix `OpenGL ES 3.0`; a real ES 3.1 context should clear it.
- ADR-001 section B: bedrock-mc `agent` head ecc69c3 bumps to upstream launcher v1.8.8 (Minecraft 1.26.70.3).
  PLAN.md: ANGLE on Vulkan through MoltenVK gives ES 3.1 on M-series (mcpelauncher-client PR 158).
- The installed upstream app has `Contents/Frameworks/mvk-angle/` (libEGL, libGLESv2, libMoltenVK, MoltenVK_icd.json),
  CFBundleVersion 0.2.565. Nasir allowed (2026-12-18, "implement whatever needs to be implemented" for the latest
  versions) copying that folder into scratch for this spike, on S-8's terms: copies stay in scratch, nothing is run
  from the app, nothing goes into the repo. Licence of shipping them stays with S-5/ADR-005.
- The download uses the Google account already signed in to bmac (Keychain). If macOS asks for the Keychain password
  or anything else needs Nasir, stop and report; never type credentials.
- Use scratch data folders and XDG_* for every run; start the client directly (SIP strips DYLD_* through nohup).
- Screenshots: the main session holds Deskward; leave the run going, report its pid, and stop.

## Log
- 2026-12-18 Nasir (voice): focus on supporting the latest releases; don't worry about old versions.
- 2026-12-18 core-builder (Fable 5.2): 1.26.71.1 downloaded with the CLI after Nasir signed in again (T-028's single
  Keychain item; the old per-key items are stale), 1065.0 MB, manifest kept. mvk-angle loads (MoltenVK 1.4.1).
  The game never starts: a linker page-rounding bug (fixed in scratch) and Google Play's PairIP protection on
  libPlayFabMultiplayer/libmaesdk/libminecraftpe. Upstream's mcpelauncher-updates (MIT, read and built from source
  only) covers up to 1.26.45 and works by swapping in unprotected libraries; its validation step uses the Google
  token and accepts Play's terms. No ES 3.1 line, no screenshots: acceptance 2 and 3 not met (negative result).
- 2026-12-18 merged as 0fcf2ce via task-finish (full gate PASS on the second run; the first stalled on a covered
  window). ADR-010 proposed; route choice waits on Nasir.
