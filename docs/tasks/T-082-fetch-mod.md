---
id: T-082
title: Fetch the compatibility mod from its Riftal-Games release and check it by hash
milestone: M3b
area: backend
status: in_progress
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
