---
id: T-087
title: Fetch a recipe version's launch files as part of its download
milestone: M3b
area: backend
status: in_progress
depends_on: [T-086]
e2e: false
paths:
  - crates/launcher-core/src/install/**
  - crates/launcher-core/src/launch_files/**
  - crates/launcher-core/tests/install.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/versions_download.rs
---

## Goal
Downloading a version that has a launch recipe leaves it ready to start: the game version, then its launch files,
in one download with one progress total. An installed version whose launch files are missing gets only those.

## Acceptance
- [ ] For a version with a recipe, the download fetches the version (unless already complete), then the recipe's
      substitutes and public launch files that are missing or wrong. It is refused as already installed only when
      the version and every launch file are in place. Versions without a recipe behave as today. Tests.
- [ ] One `Planned` event whose total includes the launch files still needed (a substitute counts at its recipe
      size), then `File` and `Progress` events for each launch file, named by its source id (`playfab`, `graphics`,
      `mod`, `libmaesdk`). A test checks the event order.
- [ ] A failed launch-file fetch leaves the installed version in place, and the next download fetches only what is
      still missing (a test counts the mock's requests). Terms required for 1.26.0.2 fail the same way as for the
      version itself.
- [ ] `bmac versions download <name>` uses it and prints the launch files' progress lines like the APKs'. CLI test.
- [ ] `scripts/gate.sh fast` passes. Live, run by the main session: with `launch-files/` moved aside on the real
      data folder, `just bmac versions download 1.26.71.1` fetches only the launch files, `bmac launch <id> --check`
      prints `ready`, and a world loads (Deskward).

## Out of scope
- Tauri and UI (T-088 onwards). Fetching launch files for a version the player did not download.

## Context
- ADR-015 decision 4 (`libmaesdk.so` with the player's download of 1.26.71.1, no extra prompt) and decision 5
  (PlayFab and the mod at setup or first Play; graphics at setup, decision 3).
- install/mod.rs today: `AlreadyInstalled` before asking Google, `Planned` once after the plan. Keep its guarantees:
  no version folder on failure, `.part` files kept for resume, no URL or cookie in errors and events.
- The recipe is looked up by the exact version name, as `launch::recipe_versions` lists it.

## Log
