---
id: T-007
title: Extract base and split APKs into a game version folder
milestone: M3a
area: backend
status: done
depends_on: [T-006]
e2e: false
paths:
  - crates/launcher-core/src/apk/**
  - crates/launcher-core/src/paths.rs
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/tests/extract*.rs
---

## Goal
`launcher-core` turns one base APK plus its split APKs into `<data dir>/versions/<versionName>/` in the layout
`mcpelauncher-client -dg` expects, atomically, and refuses inputs that would give a broken or unsafe folder.

## Acceptance
- [x] `cargo test -p launcher-core extract` passes against APKs from `apk::fixture` (T-006), covering: the mapping table below, the
      manifest taken from the base APK only, mixed package or versionCode refused, a package outside the three
      allowed ones refused, a missing `lib/arm64-v8a/libminecraftpe.so` refused
- [x] A zip entry with `..`, an absolute path or a symlink is refused (zip-slip test), and nothing is written outside
      the temp folder
- [x] An interrupted or failed extraction leaves no `versions/<versionName>` folder (temp folder, then rename)
- [x] `paths::data_dir()` is `~/Library/Application Support/bmac` unless `BMAC_DATA_DIR` is set (tests use a temp dir)
- [x] `scripts/gate.sh fast` passes

## Out of scope
- A CLI command that imports APKs from disk: ADR-002 question 2 (APK import without a licence check) is open, so
  extraction is reached only through `bmac versions download` (T-016).
- Registering the folder for launch (M1 registry). Reading or writing upstream's `versions.ini`.

## Context
- Versions go in bmac's own `~/Library/Application Support/bmac/versions/`, never upstream's `mcpelauncher` folder (Nasir, 2026-12-17).
- Mapping (ADR-002 step 6, `[ext] include/mcpelauncher/minecraft_extract_utils.h:19-39`):
  `assets/...` to `assets/...`; `res/raw/...` to `assets/...`; `res/drawable-xxxhdpi-v4/icon.png` to `assets/icon.png`;
  `lib/...` to `lib/...`; base `AndroidManifest.xml` to `AndroidManifest.xml`.
- Checks (`[ui] apkextractiontask.cpp:55-151`): same package and versionCode across APKs; package is
  `com.mojang.minecraftpe`, `com.mojang.minecrafttrialpe` or `com.mojang.minecraftedu`; `lib/arm64-v8a/libminecraftpe.so` present.
  `[ui]` is GPL-3.0 and `[ext]` MIT: read for behaviour, write fresh Rust (subject to ADR-005).
- Folder layout: `docs/upstream/client-cli.md` "The game folder". S-1's launch step uses this folder as `-dg`.
- Data dir: bmac's own folder, not upstream's `~/Library/Application Support/mcpelauncher` (ADR-002 question 3 is open).
  If `versions/<versionName>` already exists, refuse with a clear error; replacing is a later choice.

## Log


- 2026-12-17 builder (backend-builder): `apk::extract::extract_version` checks every name, type, size and collision
  before writing, extracts to `versions/.extract-*` and renames into place; refuses an existing version folder.
  `paths::data_dir()` is bmac's own Application Support folder.
- 2026-12-17 reviewer: PASS. 25 mutations caught; APFS case and Unicode-normalisation collisions refused. Fixes:
  refuse a symlinked data or versions folder; `BMAC_DATA_DIR` only in debug builds (main session's call); dead
  CRC block removed; read-limit and directory-with-data tests; race and no-fsync documented; tests trimmed.
- Size: about 2,000 changed lines (about 950 tests) against the 400-line rule. Accepted rather than re-split; the
  task should have been two (paths, extract). Planner note: count tests in the size estimate.
- 2026-12-17 merged as c49bb6f via task-finish (rebase, full gate PASS, squash, push).
- Follow-ups in T-016: clean leftover `.extract-*` folders; pass free disk space into the limits. Risk for T-023:
  two entries mapping to one file are refused, where upstream keeps the last.
