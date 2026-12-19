---
id: T-055
title: Start a profile's game from the CLI with bmac launch
milestone: M1
area: backend
status: done
depends_on: [S-15]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/launch.rs
  - docs/upstream/core-build.md
  - docs/upstream/client-cli.md
---

## Goal
`bmac launch <profile id>` starts the profile's game version on the pinned engine, in a window titled with the
profile's name. This is the thinnest end-to-end slice. The client's output goes to the terminal, and the command
returns when the game exits.

## Acceptance
- [ ] `cargo test -p launcher-core launch::` passes. Tests cover the argv, the environment and the run folder for a
      1.26.71.1 profile (see "Launch recipe"). They also cover refusals, each naming what is missing: no version,
      version not installed, no recipe for the version, engine not built, and a missing launch file.
- [ ] `bmac launch <id> --dry-run` prints the executable, the arguments and the environment it would use, and writes
      nothing. A test in crates/launcher-cli/tests/launch.rs runs it with a temp `BMAC_DATA_DIR` and a fake engine
      folder.
- [ ] Live, run by the main session through Deskward on a profile named "Survival" on 1.26.71.1, with the launch
      files filled per docs/manual/M1-launch-files.md: `just bmac launch <id>` opens a window titled "Survival".
      The menu bar shows "bmac". The terminal shows `Loaded Minecraft library` and an `OpenGL ES 3.1` version line,
      and a world loads.
- [ ] Nothing is written to `~/Library/Application Support/mcpelauncher` during that run (listing before and after).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Stopping beyond Ctrl+C reaching the client (T-056), log files (T-057), one game at a time (T-058), hash checks of
  the launch files (T-059), versions other than 1.26.71.1, Tauri and UI.

## Launch recipe (1.26.71.1)
- Engine: `<core cache>/<commit>/build/mcpelauncher-client/mcpelauncher-client`. `<commit>` comes from `core.lock`,
  read at compile time. `<core cache>` is `~/Library/Caches/bmac/core`, or `$BMAC_CORE_CACHE` in debug builds only,
  as fetch-core.sh does. The folder must hold `.built`. Start it through `gamebundle::ensure`'s executable, directly,
  never through `open`.
- Graphics: if `<commit>/build/Frameworks/mvk-angle` does not exist, link it to `<data dir>/launch-files/mvk-angle`.
  The client looks for `../Frameworks/mvk-angle` beside its resolved path (client-cli.md). Leave a real folder there
  untouched. No `DYLD_LIBRARY_PATH` and no `ANGLE_DEFAULT_PLATFORM`: the client sets the graphics variables itself
  for 1.26.10 and later.
- Game folder: a run folder `<data dir>/game-run/1.26.71.1/`, rebuilt on each launch. It links every entry of the
  version folder, but `lib/arm64-v8a/` is a real folder with a link per file. In it, `libmaesdk.so` links to
  `<data dir>/versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so` (ADR-013 decision 1). The downloaded version folder is
  never changed.
- Arguments: `-dg <run folder> -dd <data dir>/profile-data/<id> -dc <data dir>/game-cache/<id> -wt <profile name>
  -ww 1280 -wh 720 -m <data dir>/launch-files/mods`. The profile name is passed as one argument.
- Environment: `XDG_DATA_HOME=<data dir>/game-xdg/data`, `XDG_CACHE_HOME=<data dir>/game-xdg/cache`. Otherwise
  the client puts its `file_handler` socket in upstream's folder (ADR-001).
- Working directory: the profile's data folder, never a game folder (client-cli.md, "Working-directory rule").
- Refuse to start when `launch-files/mods/patches/v1.26.0.2/` exists, because the mod would copy libraries into
  the game folder (S-15).

## Context
- ADR-008: a profile has its own worlds, so `-dd` is per profile. `profiles.rs` keeps ids that are never reused.
- Working launches to copy from: docs/upstream/latest-release.md ("Launch command"), latest-release-run.md ("Runs",
  c4), local-world-join.md, core-build.md ("Start a game"). T-049 (helper bundle), T-051 (`-wt`, strip hidden by
  default), T-054 (sign-in window beside the client).
- Upstream's runs put the mod in `<data dir>/mods/`. If `-m` does not load it with its `patches/` (look for
  `[ModLoader] Loaded 1 mods`), say so and link `<profile data>/mods` to `launch-files/mods` instead. Record which one
  works in client-cli.md.
- A Unix socket path is at most 103 bytes. If `<XDG_DATA_HOME>/mcpelauncher/file_handler` is longer, refuse with a
  clear error.
- Update core-build.md "Install layout" for the `Frameworks/mvk-angle` link.
- No personal paths in code, tests or docs.

## Log
- 2026-12-19 Nasir allowed the main session to copy the earlier test copies (ANGLE/MoltenVK set, the mod built from
  source, PlayFab 1.9.5) into `<data dir>/launch-files/` for local testing; done. 1.26.0.2 stays installed.

## Result
Merged 3cb5573 (2026-12-19), full gate PASS. `bmac launch <id> [--dry-run]` plans without writing, lays out the
run folder (links only), the `Frameworks/mvk-angle` link and the helper bundle, strips `DYLD_*` and
`ANGLE_DEFAULT_PLATFORM`, and returns the game's exit code. Live (main session, Deskward): profile "Survival" on
1.26.71.1 opened a window titled "Survival" with "bmac" in the menu bar; the log shows `Loaded Minecraft library`
and `OpenGL ES 3.1 (ANGLE 2.1.44625 …)`; a Creative world loaded (`Player Spawned`). Upstream's
`Application Support/mcpelauncher` and `Caches/mcpelauncher` did not exist before or after. Untested: Ctrl+C
(T-056), two launches of one version (T-058).
