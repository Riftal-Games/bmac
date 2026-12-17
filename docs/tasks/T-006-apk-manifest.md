---
id: T-006
title: Read package and version from an APK's binary manifest
milestone: M3a
area: backend
status: done
depends_on: [S-6]
e2e: false
paths:
  - Cargo.toml
  - Cargo.lock
  - crates/launcher-core/Cargo.toml
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/src/apk/**
  - crates/launcher-core/tests/apk*.rs
  - crates/launcher-cli/src/**
---

## Goal
`launcher-core` reads `package`, `versionCode`, `versionName` and `split` from the binary `AndroidManifest.xml`
inside an APK, and `bmac apk info <file.apk>` prints them.

## Acceptance
- [x] `cargo test -p launcher-core apk::manifest` passes, with synthetic fixtures for a base APK, a split APK,
      a manifest with UTF-8 and one with UTF-16 string pools, and a truncated file (error, no panic)
- [x] Fixtures are generated at test time by `apk::fixture` (behind a non-default cargo feature `fixtures`), which
      writes a tiny non-game binary manifest and zips it; no `.apk` file is committed (`.gitignore` blocks them)
- [x] `cargo run -p launcher-cli -- apk info <generated fixture>` prints the four fields (paste the output)
- [x] A zip entry larger than a set limit (for example 1 MB for the manifest) is refused before it is read
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Extracting files (T-007). Checking that the package is a Minecraft one (T-007).

## Context
- ADR-002 step 6: upstream reads these four fields with mcpelauncher-apkinfo (MIT, `[apk] src/apkinfo.cpp:13-20`)
  and axml-parser (MIT). Read for behaviour only; write fresh Rust, subject to ADR-005.
- Crate choice (AXML crate or own reader, zip crate) comes from ADR-006 (S-6).
- `docs/upstream/client-cli.md`: the client reads package and versionCode from this file for game 1.26.10+.
- Hard rule 1: no game files in the repo, including as fixtures. `.gitignore` ignores `*.apk` and `*.so`.
- `apk::fixture` is reused by T-007 (whole synthetic base and split APKs with a fake `libminecraftpe.so` entry),
  T-016 and the E2E mock server (T-022). Keep it `#[doc(hidden)]` and out of default features. The gate runs
  `cargo test --workspace` with no features, so make `launcher-core` a dev-dependency of itself with
  `features = ["fixtures"]` (or an equivalent) so integration tests that use it run in the gate.

## Log


- 2026-12-17 builder (backend-builder): bmac-owned AXML reader (apk/manifest/axml.rs) and `bmac apk info`. Reads only
  the first string pool and `<manifest>` element, every offset bounds-checked; 1 MiB cap on the manifest entry before
  and while reading; strict package/split/versionName rules (versionName becomes the version folder name). Test APKs
  are generated at run time under the off-by-default `fixtures` feature; apk-info-axml is a dev-dependency only.
- 2026-12-17 reviewer: PASS. Hostile inputs (u32::MAX counts, deflate bomb, 50,000-entry zip, 400,000 random edits)
  all error without panic. Fixes applied: raw-string-only as ADR-006 says, tests for the read cap and non-ASCII
  UTF-8, checked additions.
- 2026-12-17 merged as 84b0c92 via task-finish (rebase, full gate PASS, squash, push).
- For ADR-005: zip 9.9 pulls in nix, typed-path, constant_time_eq, zeroize, cfg_aliases (MIT/Apache/CC0).
