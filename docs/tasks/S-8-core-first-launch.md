---
id: S-8
title: Launch a downloaded game from the terminal with bmac-core (ADR-001)
milestone: M0
area: core
status: done
depends_on: [S-1, T-023]
e2e: false
paths:
  - docs/decisions/ADR-001-*.md
  - docs/upstream/core-build.md
---

## Goal
Prove the base chosen in ADR-001 starts the game version Nasir downloaded through bmac (1.21.72.01, T-023).
No product code: build in a scratch clone outside the repo.

## Acceptance
- [x] bmac-core at the commit in `core.lock` is built in a scratch clone; the build tail is pasted in ADR-001.
- [x] ADR-001 records the ANGLE libraries used for the launch: where they were copied from, their arm64 check
      (`file`/`lipo -info`) and the ANGLE commit they report, plus the env vars or paths the client used to find them.
- [x] A terminal launch of the game in `$BMAC_GAME_DIR` is pasted in ADR-001: the exact command, and a log tail that
      contains `Loaded Minecraft library` and the GL version line with the OpenGL ES version it reports.
- [x] ADR-001 Consequences lists the ES 3.1 check on a 1.26.x build as open, with what it needs.
- [x] `git diff --stat main` lists only files in `paths`.

## Out of scope
- Patches in bmac-core, packaging ANGLE, `scripts/smoke-launch.sh`, any Rust code (M1).

## Context
- Nasir allows (2026-12-17) copying `libEGL.dylib` and `libGLESv2.dylib` (arm64 Metal build) from the installed
  upstream launcher app's `Contents/Frameworks/` into the scratch folder. Run nothing from that app. Never commit them.
- `BMAC_GAME_DIR` is set in `.env.local` after T-023. Never copy game files anywhere.
- S-1's builder measured both bases and the ANGLE lookup (ADR-001): the client loads `libEGL.dylib` by bare name, so
  `DYLD_LIBRARY_PATH` or an rpath must reach it.
- No screenshot unless Nasir grants Screen Recording or takes one himself; log lines are the evidence.

## Log
- 2026-12-18 Nasir: the agent may take the launch screenshot itself with Deskward (one screenshot of the game window, approved by Nasir on the Deskward panel). Use `BMAC_GAME_DIR="$HOME/Library/Application Support/bmac/versions/1.21.72.01"` for the launch; don't read or edit .env.local. Note: that folder's `assets/` holds a nested `assets/` (from split_install_pack); check what the client expects.
- 2026-12-18 core-builder: bmac-core at fb58aa2 built in scratch (457 steps, 0 errors); ANGLE libEGL/libGLESv2
  copied from the upstream app, found via DYLD_LIBRARY_PATH with ANGLE_DEFAULT_PLATFORM=metal; 1.21.72.01 loaded,
  `[GL] Version: OpenGL ES 3.0.0 (ANGLE 2.1.24882 …)`. The nested assets/assets layout is what the client expects.
  The client always opens a file_handler socket in its default data folder, so launches set XDG_DATA_HOME and
  XDG_CACHE_HOME (M1 must too). `nohup` strips DYLD_LIBRARY_PATH (SIP).
- 2026-12-18 main session via Deskward (Nasir approved): game window, sign-in prompt skipped, "This device is no
  longer supported" notice (now S-9), main menu, a new Survival world rendered and moved with W.
- 2026-12-18 merged as 0fc1ae8 via task-finish (full gate PASS).
