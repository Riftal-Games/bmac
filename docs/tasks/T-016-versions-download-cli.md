---
id: T-016
title: Download a game version from Google Play into a version folder
milestone: M3a
area: backend
status: done
depends_on: [T-007, T-008, T-015]
e2e: false
paths:
  - crates/launcher-cli/Cargo.toml
  - crates/launcher-core/Cargo.toml
  - Cargo.toml
  - Cargo.lock
  - crates/launcher-core/src/install/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/tests/install*.rs
  - crates/launcher-core/tests/fixtures/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
---

## Goal
`bmac versions download <versionName>` gets the delivery plan, downloads every APK with progress and resume,
extracts them into `<data dir>/versions/<versionName>/`, deletes the APKs, and prints the folder path that S-1's
launch step passes as `-dg`.

## Acceptance
- [x] `cargo test -p launcher-core install::` passes: a full run against `mockito` serving a fixture delivery plan and
      synthetic APKs ends with the expected folder layout, using the in-memory token store and a temp data dir
- [x] Rerunning after an interrupted download resumes the `.part` files instead of starting over (test)
- [x] A size or hash failure on any APK leaves no version folder and no APKs behind (test)
- [x] The CLI prints one progress line per file at most every 500 ms, then the final path, and never a URL
      (binary test captures stdout and stderr and checks there is no `http` substring)
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Tauri commands and UI (T-018, T-021). Keeping APKs after extraction. Registering the folder for launch (M1).

## Context
- From T-015: `delivery::plan` returns the `Plan` (files, sizes, digests, secret URLs and cookie, `total_size()`,
  `http_origins()`); pass `http_origins()` into `download::Download::http_origins`. When a file has no usable digest
  (size check only), say so once per file in the CLI output (never the URL). Version names come from the versiondb
  list (`bmac versions check` already maps them). CLI binary tests can seed the memory store with
  `BMAC_TOKEN_STORE_SEED` (debug only). Tests needing the plain-http mock are `#[cfg(debug_assertions)]`; before
  reporting also run release clippy and release tests.
- From T-007's review: a killed extraction leaves `versions/.extract-<version>-<pid>-<n>` (up to about 1.5 GB). Remove
  those whose process is gone before a new extraction starts. Pass free disk space from T-008 into
  `Limits::max_total_bytes`.
- Versions go in bmac's own `~/Library/Application Support/bmac/versions/`, never upstream's `mcpelauncher` folder (Nasir, 2026-12-17).
- Upstream: download to a temp folder, extract, delete APKs (ADR-002 steps 5 and 6;
  `[ui] googleapkdownloadtask.cpp:34-57,77-89,229-280`). bmac keeps its temp files under `<data dir>/downloads/`.
- Building blocks: T-007 (extract), T-008 (download), T-015 (plan). This task only wires them; it adds no protocol code.
- Terms required and not accepted: stop before any download with the T-014 message.

## Log


- 2026-12-17 builder (backend-builder): `install::download_version` validates the name, refuses symlinked data,
  versions, downloads and downloads/<name> folders, refuses an installed version before asking Google, gets the plan
  (terms first), downloads into `<data dir>/downloads/<name>/` with resume, checks the base APK's versionName and
  versionCode, removes stale `.extract-*` folders (exact pattern, PID gone via rustix, no symlinks), extracts with
  free space as the limit, deletes the APKs. `bmac versions download <name>` prints throttled progress and the path.
- Main-session decisions: no APK bytes in the repo, not even synthetic hex (the CLI test builds its APKs at test
  time through the `fixtures` feature as a dev-dependency; a normal build has no `fixtures`); rustix `process`
  feature for the PID check; paths widened to the Cargo manifests. After one file's hash failure, other verified
  `.part` files stay for resume.
- 2026-12-17 reviewer: PASS. Fixes: a symlinked downloads/<name> is refused; `.part` files are kept only after a
  download failure (WrongVersion and extraction failures delete the download folder); APKs left by a killed
  extraction are re-checked, not fetched again; a failed APK delete is reported.
- Size: about 1,470 lines (about 1,000 tests) against the 400-line rule. Accepted.
- 2026-12-17 merged as 7a1be71 via task-finish (rebase, full gate PASS, squash, push).
- Follow-up: `.part` files from an abandoned download stay in downloads/ until the user retries (a cleanup action
  belongs in the UI, T-021).
