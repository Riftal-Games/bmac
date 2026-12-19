---
id: T-073
title: List only versions bmac can launch
milestone: M1
area: backend
status: done
depends_on: [T-060]
e2e: true
paths:
  - crates/launcher-core/src/compat.rs
  - crates/launcher-core/src/versiondb/**
  - crates/launcher-core/examples/mock_google.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
  - src-tauri/src/tests.rs
  - e2e/specs/**
---

## Goal
Nasir (2026-12-19): versions without a launch recipe (1.19.70 to 1.21.73) are hidden, not shown greyed. Only
versions that can play are listed.

## Acceptance
- [ ] `runs_on_this_mac` is true only for versions with a launch recipe; the 1.19.70 to 1.21.73 range check is gone
      (tests in compat; versiondb and src-tauri tests updated to a recipe version).
- [ ] The mock Google (`mock_google.rs`) serves 1.26.71.1 as its newest version, so the E2E download still runs
      end to end against a listed version.
- [ ] `bmac versions remote` help text and `versiondb` docs describe the flag as "bmac can launch it".
- [ ] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` pass.

## Out of scope
- Removing already-installed old versions from disk.

## Context
- T-060 Result (recipe versions count as running); T-059 recipe (`launch::recipe_versions`).

## Log

## Result
Merged 1830e49 (2026-12-19), full gate PASS. `runs_on_this_mac` is true only for launch-recipe versions; the
1.19.70 to 1.21.73 range (`MACOS_ARM64`, `SupportedRange`) is gone. The mock serves 1.26.71.1; the E2E spec checks the
picker and Get the game list only it. Left as is: the CLI's `in-range`/`out-of-range` labels (output format);
Get the game's "Show all versions" still shows others greyed (that screen goes in T-041).
