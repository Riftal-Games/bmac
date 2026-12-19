---
id: T-082
title: Fetch the compatibility mod from its Riftal-Games release and check it by hash
milestone: M3b
area: backend
status: done
depends_on: [T-078, T-081]
e2e: false
paths:
  - crates/launcher-core/src/launch_files/**
  - crates/launcher-core/src/launch/recipe.rs
  - crates/launcher-core/src/launch/tests.rs
  - crates/launcher-cli/tests/launch.rs
  - crates/launcher-cli/tests/launch_files.rs
  - docs/upstream/client-cli.md
---

## Goal
`bmac launch-files fetch` places `launch-files/mods/libmcpelauncher-updates.so` from release `bmac-1` of
Riftal-Games/mcpelauncher-updates, and the launch check accepts only that build.

## Acceptance
- [ ] The sources table takes a plain file as well as a zip. It gains the mod's release asset with the URL, size and
      sha256 docs/upstream/compat-mod.md records, placed at `launch-files/mods/libmcpelauncher-updates.so`. Tests.
- [ ] The recipe checks the mod by size and sha256 (`Expect::Sha256`) instead of the arm64 ELF header, citing
      compat-mod.md. `BMAC_LAUNCH_HASHES` can override it like the others. `is_arm64_elf` and `Expect::Arm64Elf` go
      if nothing else uses them. Tests in launch:: and crates/launcher-cli/tests/launch.rs updated.
- [ ] client-cli.md's launch-files table shows the mod's row checked by sha256.
- [ ] Live, run by the main session on the real data folder: `bmac launch <id> --check` names the compatibility
      mod as not the expected build while the S-11 copy is there; `just bmac launch-files fetch` replaces it; then
      `--check` prints `ready`.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Building the mod (T-078). Other game versions' mod builds.

## Context
- ADR-015 decision 5: the mod is fetched by hash from the Riftal-Games release. The S-11 rule stands: bmac never
  fetches or runs upstream's prebuilt release.
- The allowed hosts are GitHub's release hosts from ADR-016, the same as for the other two archives.

## Log
- 2026-12-19 From T-078: the live check loads a world with the fetched mod (T-078 reached the menu only).

## Result
Merged (2026-12-19), full gate PASS (second run; the first failed a UI wait under load, see T-096). Sources can be
plain files (`file`); the table gains release bmac-1's asset. The recipe checks the mod by sha256 e86e24c3… and
1,002,672 bytes; the arm64-ELF check is gone. Live fetch into a scratch folder placed the asset; a second run printed
only `ready`. Still to fix (T-094): docs/manual/M1-launch-files.md still names S-11's mod, and the `WrongBuild` doc
in launch/mod.rs still says "not an arm64 ELF" for the mod.
- 2026-12-19 Main session live check: `bmac launch --check p2` named the mod while the S-11 copy was in place; `bmac launch-files fetch` replaced it with bmac-1 (e86e24c3…; old copy backed up outside the repo) and printed `ready`; `--check` then `ready`. `bmac launch p2` loaded the existing world: log line "Player Spawned", PlayFab 1.9.5 preloaded, ANGLE 2.1.44625. Stopped with `bmac stop`.
