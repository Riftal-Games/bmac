---
id: T-078
title: Build the compatibility mod reproducibly and publish it as a Riftal-Games release
milestone: M3b
area: core
status: done
depends_on: [T-077]
e2e: false
paths:
  - (Riftal-Games/mcpelauncher-updates) branch bmac: scripts/build-bmac.sh, README.md
  - (Riftal-Games/mcpelauncher-updates) release bmac-1
  - docs/upstream/compat-mod.md
---

## Goal
Anyone with the pinned Android NDK can rebuild `libmcpelauncher-updates.so` from the `bmac` branch and get the same
sha256 as the release asset bmac will fetch.

## Acceptance
- [ ] `scripts/build-bmac.sh` on `bmac` refuses any NDK other than 27.1.12297006, builds the arm64 mod with fixed
      options and path-independent output (for example `-ffile-prefix-map`), and prints the `.so`'s size and sha256.
      Two fresh clones at two different paths give the same sha256 (paste both runs' last lines).
- [ ] `file` on the output says ELF 64-bit LSB shared object, ARM aarch64. `strings` finds no `S-11` and no Google
      Play endpoint (paste the commands and their empty output).
- [ ] Release `bmac-1`, tagged on the `bmac` commit the script built, holds `libmcpelauncher-updates.so`,
      `SHA256SUMS` and the licence texts of what is linked in. Its notes give the source commit, the NDK version and
      the command. `curl -sL <asset url> | shasum -a 256` matches the script's output (paste).
- [ ] Live, run by the main session: the release asset copied into `<data dir>/launch-files/mods/` (the S-11 copy
      moved aside) lets `just bmac launch <Survival id>` load a world on 1.26.71.1. The log shows
      `[ModLoader] Loaded 1 mods`, `libPlayFabMultiplayer.so` loaded from `mods/patches/`, and `Player Spawned`.
- [ ] docs/upstream/compat-mod.md records the release URL, the asset's size and sha256, and how to rebuild.
      `scripts/gate.sh fast` passes.

## Out of scope
- bmac fetching the asset (T-082). CI builds in the mod repository. Releases for other game versions.

## Context
- ADR-015 section 2, "Build": the NDK, the two CMake steps (the host `protoc` step goes if T-077 removed protobuf).
- A public act Nasir approved (ADR-015 decision 2): built `.so` files are published as release assets with their
  sha256. Commits and the tag use a GitHub noreply address.
- The recipe still checks the mod only for an arm64 ELF header (recipe.rs), so the live check needs no hash override.
- If the world does not load with the new build, stop and report: the narrower window or a removed file is the
  first suspect.

## Log
- 2026-12-19 From T-077: the PairIP bridge in src/main.cpp is compiled out only with -DMCPELAUNCHER_UPDATES_STANDALONE=ON (off by default), so the release build must set it; the .so is unstripped and carries build paths (two checkouts gave different hashes), so the build must be stripped and path-independent.

## Result
Merged (2026-12-19). Release github.com/Riftal-Games/mcpelauncher-updates/releases/tag/bmac-1 (tag on fb40a99):
`libmcpelauncher-updates.so`, 1,002,672 bytes, sha256 e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b,
plus SHA256SUMS, LICENSE and the NDK's NOTICE files. `scripts/build-bmac.sh` (NDK 27.1.12297006, -g0, prefix maps,
strip-all, STANDALONE=ON) gave the same hash from two fresh clones and another NDK path. Smoke launch of p2 with the
asset passed (mod and PlayFab preload loaded). Not done: a world load (carried to T-082's live check). Open for
Nasir (ADR-005): which NDK notices the binary must carry.
