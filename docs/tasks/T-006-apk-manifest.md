---
id: T-006
title: Read package and version from an APK's binary manifest
milestone: M3a
area: backend
status: in_progress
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
- [ ] `cargo test -p launcher-core apk::manifest` passes, with synthetic fixtures for a base APK, a split APK,
      a manifest with UTF-8 and one with UTF-16 string pools, and a truncated file (error, no panic)
- [ ] Fixtures are generated at test time by `apk::fixture` (behind a non-default cargo feature `fixtures`), which
      writes a tiny non-game binary manifest and zips it; no `.apk` file is committed (`.gitignore` blocks them)
- [ ] `cargo run -p launcher-cli -- apk info <generated fixture>` prints the four fields (paste the output)
- [ ] A zip entry larger than a set limit (for example 1 MB for the manifest) is refused before it is read
- [ ] `scripts/gate.sh fast` passes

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
