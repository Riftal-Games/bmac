---
id: S-1
title: Choose the engine base for bmac-core (ADR-001)
milestone: M0
area: core
status: in_progress
depends_on: [S-2]
e2e: false
paths:
  - docs/decisions/ADR-001-*.md
  - docs/upstream/core-build.md
  - core.lock
  - scripts/fetch-core.sh
---

## Goal
Answer: which base, upstream `mcpelauncher-manifest` main or the bedrock-mc fork, builds on this Mac and starts
a game from the terminal? Build both, measure, pick one. The game on disk is an older version (1.21.73 or earlier,
Nasir's choice on 2026-12-17), so this spike proves build and launch; OpenGL ES 3.1 on 1.26.x stays open.
Time box: two sittings. If neither base renders by then, stop and write the ADR with what was measured.
No product code: build in a scratch clone outside the repo, and record any source change as a diff or PR link in the ADR.

## Acceptance
- [ ] ADR-001 (Context/Options/Decision/Consequences filled) has one Options entry per base with its commit SHA,
      build result, build time and launch result. The configure and build output tail of each base is pasted.
- [ ] ADR-001 lists the exact build recipe of the chosen base: brew packages with versions, submodule SHAs and cmake flags.
- [ ] ADR-001 names where ANGLE and MoltenVK come from (repo and commit, or package and version), plus how the client finds them at run time (paths, env vars).
- [ ] A terminal launch of the game in `$BMAC_GAME_DIR` with the chosen base is pasted in ADR-001: the exact command, and a log tail
      that contains `Loaded Minecraft library` and the GL version line, with the OpenGL ES version it reports. The game
      version is stated. ADR-001 Consequences lists the ES 3.1 check on a 1.26.x build as open, with what it needs.
- [ ] `core.lock` has `repo=` set to the `Riftal-Games/bmac-core` fork and `commit=` set to the measured SHA. `git diff --stat main` lists only files in `paths`.

## Out of scope
- Patches carried in bmac-core (M1). If the base needs a change to build or render, the ADR lists it; M1 lands it.
- Making `scripts/fetch-core.sh` fetch ANGLE and MoltenVK or run in CI (M1 task 1). In this spike it may only
  get the measured cmake flags in place of its placeholder line.
- `scripts/smoke-launch.sh`, any Rust code.

## Context
- Needs Nasir before the launch step: a game version he owns on disk (1.21.73 or earlier, downloaded through the
  upstream launcher), with `BMAC_GAME_DIR` set to that version folder in `.env.local` (docs/PLAN.md, M0).
  Building and measuring both bases does not need it and can run first.
- Needs Nasir mid-spike: after the Decision is drafted, Nasir creates the fork
  (`gh repo fork <base> --org Riftal-Games --fork-name bmac-core`) or approves that command. Pin `core.lock` only after the fork exists.
- docs/PLAN.md "Facts checked on 17 Dec 2026": upstream macOS is experimental (game 1.19.70 to 1.21.73); ANGLE Metal
  gives ES 3.0 only; ANGLE on Vulkan through MoltenVK gives ES 3.1 (minecraft-linux/mcpelauncher-client PR 158);
  bedrock-mc release client-v0.1.3. The bedrock-mc README is not verified yet: read it first.
- Upstream graphics repos: minecraft-linux/angle (patches), minecraft-linux/osx-angle-ci (ANGLE CI build),
  minecraft-linux/osx-packaging-scripts and macos-builder (how upstream builds the macOS app).
- Upstream build deps per old docs: `brew install cmake libpng openssl@1.1 qt@5`. Homebrew may no longer offer
  `openssl@1.1`; record what was used instead. The client build should not need Qt; say whether it did.
- docs/upstream/client-cli.md (from S-2): the launch command and the game folder layout.
- Hard rules: no game files in either repo; no personal paths in the ADR (write `$BMAC_GAME_DIR`).
- `screencapture` lacks Screen Recording permission in agent shells (T-001 log). Log lines are the evidence; a screenshot only if Nasir grants the permission or takes one himself.

## Log
