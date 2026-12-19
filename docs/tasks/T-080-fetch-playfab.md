---
id: T-080
title: Fetch PlayFab 1.9.5 by hash with bmac launch-files fetch
milestone: M3b
area: backend
status: done
depends_on: [S-16, T-079]
e2e: false
paths:
  - crates/launcher-core/src/launch_files/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/src/launch/mod.rs
  - crates/launcher-core/src/launch/recipe.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/launch_files.rs
  - docs/upstream/client-cli.md
---

## Goal
The thinnest slice of ADR-015's fetch route: `bmac launch-files fetch` downloads Microsoft's PlayFab 1.9.5 zip from
its fixed URL, checks it, and leaves `launch-files/mods/patches/libPlayFabMultiplayer.so` in place with the hash the
recipe expects.

## Acceptance
- [ ] New module `launch_files` with a compiled sources table: per archive its URL, size and sha256, and the entries
      it yields, each mapped to a recipe file (the recipe stays the one place expected hashes live). `fetch` downloads
      to `<data dir>/downloads/.launch-files/<name>.part` through `download::download` (so a retry resumes),
      extracts the entry to a temp sibling of its target, checks it against the recipe, and renames it into place;
      the archive is deleted afterwards. A file that already matches is skipped with no request. Tests with mockito:
      success, wrong archive hash (nothing placed, `.part` gone), wrong entry hash, an interrupted download resumed
      with `Range`, a valid file already there.
- [ ] Only the hosts S-16 lists are reached, through T-079's allowed-host list; a redirect elsewhere fails (test).
      Release builds use https only.
- [ ] Debug builds only: `BMAC_LAUNCH_SOURCES`, an absolute path to a JSON file in the table's shape, replaces the
      table; its URL origins become the allowed hosts and may be plain http. A release build ignores it (test, as
      paths.rs does for `BMAC_DATA_DIR`).
- [ ] `bmac launch-files fetch` prints a progress line per file at most every 500 ms, then `ready`; on failure it
      prints the error, never a URL, and exits 1. crates/launcher-cli/tests/launch_files.rs runs it against mockito
      with a temp `BMAC_DATA_DIR`, `BMAC_LAUNCH_SOURCES` and `BMAC_LAUNCH_HASHES`.
- [ ] `scripts/gate.sh fast` passes. Live, run by the main session with a temp `BMAC_DATA_DIR`:
      `just bmac launch-files fetch` prints `ready`, and `shasum -a 256` of the placed file is
      `09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab`.

## Out of scope
- The graphics set (T-081), the mod (T-082), `libmaesdk.so` (T-086). Fetching during a version download (T-087).
  Tauri and UI.

## Context
- ADR-015 decision 5 and the PlayFab rows: zip 20,552,544 bytes,
  `e70add39aac064af3f0d73844091d4ac60fea114256748ddd09e1e5ea0221541`; entry `bin/arm64-v8a/libPlayFabMultiplayer.so`,
  37,265,208 bytes, the recipe's `PLAYFAB_SHA256`. URL, hosts and Range support: ADR-016 (S-16).
- Write nothing outside `launch-files/` and `downloads/.launch-files/`. The leading dot keeps the folder clear of
  version names, which must start with a letter or digit (`install::plain_name`).
- The zip is untrusted input: read only the one named entry, with a size cap of its expected size, as
  apk/extract does for APKs. `zip` and `sha2` are already dependencies.
- Never create `launch-files/mods/patches/v1.26.0.2/` (T-055 refuses to start while it exists).
- Record the command and the table in client-cli.md beside "bmac's launch files for 1.26.71.1".

## Log
- 2026-12-19 Nasir: agents may download the mvk-angle and PlayFab 1.9.5 zips from GitHub for this work; mod window only up to 1.26.71.1 (2607102); remove the vendored Google-Play-API and protobuf if only validation uses them; if the zip graphics files differ, switch to them after a world-load check. Launch-files row label stays "Other files" in profileText.ts (Nasir can change it).
- 2026-12-19 S-16: GitHub served both assets via release-assets.githubusercontent.com; also allow objects.githubusercontent.com (GitHub's other release-asset host). Nasir: proceed with PlayFab v1.9.5 (its tag has no licence file; show the repository's current MIT text in the notices).

## Result
Merged 2089c2b (2026-12-19), full gate PASS. New `launch_files` module and `bmac launch-files fetch`: a table of
sources (archive URL, size, sha256, entry, target), allowed hosts github.com, release-assets.githubusercontent.com,
objects.githubusercontent.com; up to 3 attempts with a 2 s pause, each resuming the `.part`; the entry is checked
against the recipe's hash and size and renamed into place (temp opened create_new); the archive is deleted after.
Recipes that disagree on a file's hash are refused. Debug-only `BMAC_LAUNCH_SOURCES` overrides the table. Live: the
real PlayFab zip fetched into a scratch data folder gave 09265e74…; a second run printed only `ready`.
src-tauri has no mapping for the new error yet (T-088).
