---
id: T-087
title: Fetch a recipe version's launch files as part of its download
milestone: M3b
area: backend
status: done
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
- [x] For a version with a recipe, the download fetches the version (unless already complete), then the recipe's
      substitutes and public launch files that are missing or wrong. It is refused as already installed only when
      the version and every launch file are in place. Versions without a recipe behave as today. Tests.
- [x] One `Planned` event whose total includes the launch files still needed (a substitute counts at its recipe
      size), then `File` and `Progress` events for each launch file, named by its source id (`playfab`, `graphics`,
      `mod`, `libmaesdk`). A test checks the event order.
- [x] A failed launch-file fetch leaves the installed version in place, and the next download fetches only what is
      still missing (a test counts the mock's requests). Terms required for 1.26.0.2 fail the same way as for the
      version itself.
- [x] `bmac versions download <name>` uses it and prints the launch files' progress lines like the APKs'. CLI test.
- [x] `scripts/gate.sh fast` passes. Live, run by the main session: with `launch-files/` moved aside on the real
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
- 2026-12-21 Builder: `install::make_ready` downloads the version (unless complete), then the recipe's missing or
  wrong launch files, under one `Planned`; `ReadyError { Version(InstallError), LaunchFiles(FetchError) }` leaves
  `download_version` and `InstallError` as they were, so src-tauri is unchanged until T-088. The download user agent
  is one `pub(crate)` constant. Review PASS; fixes: only account refusals (not signed in, terms) from the 1.26.0.2
  plan are `Version(..)`, with one shape for not signed in whether or not the version is installed; a linked
  `substitutes/` folder is refused before a version download; a cancel test. Focused re-review PASS.

## Result
Merged 037e073 (2026-12-21), full gate PASS. Live on the real data folder with `launch-files/` moved aside:
`bmac launch p2 --check` printed `a launch file is missing: graphics (libEGL.dylib)`; `just bmac versions download
1.26.71.1` fetched only libmaesdk (6.6 MB), playfab (20.6 MB), graphics (9.5 MB) and mod (1.0 MB) in 29 s, no APK;
`--check` then printed `ready`; the 7 files are byte-identical to the set moved aside. `bmac launch p2` loaded the
existing world (Deskward; log line "Player Spawned"), and `bmac stop` quit it cleanly.
