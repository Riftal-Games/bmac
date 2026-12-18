---
id: T-031
title: List the game versions installed in bmac's data folder
milestone: M3b
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/install/mod.rs
  - crates/launcher-core/src/installed/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/versions_installed.rs
  - src-tauri/src/lib.rs
  - src-tauri/src/tests.rs
  - src-tauri/src/ipc/tests.rs
  - src-tauri/build.rs
  - src-tauri/permissions/**
---

## Goal
Callers can list the game versions that are fully installed under `<data dir>/versions/`, by name only, newest
first: launcher-core's `installed::list`, reached from `bmac versions installed` and the `versions_installed` Tauri
command. This closes the gap logged in STATUS (2026-12-18): a downloaded version still showed Download.

## Acceptance
- [x] `cargo test -p launcher-core installed::` passes, with temp-folder tests: a complete folder is listed; skipped
      are a folder without `AndroidManifest.xml` or without `lib/arm64-v8a/libminecraftpe.so`, a `.extract-*` temp
      folder, an entry that is a symbolic link, a plain file, and a name that is not a plain version name; a missing
      `versions` folder gives an empty list; a linked data or `versions` folder lists nothing; order is newest first
      by numeric parts (`1.21.100.1` before `1.21.72.01` before `1.21.9.0`).
- [x] `bmac versions installed` prints one name per line and `--json` prints `[{"name":"1.21.72.01"}]`; with nothing
      installed it prints nothing and exits 0 (CLI test with `BMAC_DATA_DIR` set to a temp folder).
- [x] `cargo test -p bmac-app` passes, with a test that `versions_installed` (data folder passed as a value, like
      `versions_remote_from`) serialises to `[{"name": ...}]` with no path in it, and the existing source tests
      pass with the new command (starts with `ipc::main_only`; lib.rs, build.rs and main-window.toml agree).
- [x] `scripts/gate.sh fast`, `cargo clippy --release --workspace --exclude bmac-app --all-targets -- -D warnings`
      and `cargo test --release --workspace --exclude bmac-app` pass.

## Out of scope
- Deleting a version, sizes, version codes, any UI (T-037 adds the wrapper).

## Context
- "Complete": `apk::extract` renames a version folder into place only once every file is written, and names its temp
  folders `.extract-<version>-<pid>-<n>` (crates/launcher-core/src/apk/extract/mod.rs). The two file checks skip
  folders made by hand or copied in half. Use `apk::MANIFEST_ENTRY` and `apk::extract::GAME_LIBRARY`; share
  install's `plain_name` rule rather than writing a second one.
- No paths leave the backend: the UI needs names only (ADR-008). An unreadable `versions` folder is the `disk` kind.
- The data folder comes from `paths::data_dir()`, mapped to `disk` on error as `download.rs` does. Run the listing
  on the blocking pool (`ipc::blocking`).
- T-033 uses this list to pick the default profile's version.

## Log
- 2026-12-18 backend-builder stopped: `install::plain_name` is private. Main session added `install/mod.rs` to paths (make it `pub(crate)`, no behaviour change).
- 2026-12-18 backend-builder: `installed::list` (complete, plain-named, non-linked folders only; newest first by
  numeric parts, ties by text), `bmac versions installed [--json]`, `versions_installed` (names only, errors `disk`).
- 2026-12-18 reviewer: PASS, no required fixes. Note for later tasks: `install` refuses `already_installed` when
  `versions/<name>` exists at all, but `list` skips incomplete folders, so a half-copied folder shows Download and
  the download then fails. Recorded on T-040.
- 2026-12-18 merged as 8f3d3de via task-finish (full gate with E2E PASS).
