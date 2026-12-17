---
id: T-025
title: Run the release-only tests in the full gate
milestone: M3a
area: infra
status: done
depends_on: []
e2e: false
paths:
  - scripts/gate.sh
  - crates/launcher-core/src/download/tests.rs
---

## Goal
`scripts/gate.sh full` also runs the Rust tests in release mode, so the checks that debug-only overrides are off in
release builds (endpoints, http, keychain, paths, download) run on every merge and in CI.

## Acceptance
- [x] `scripts/gate.sh full` runs `cargo test --release --workspace` (or the narrower set that covers every
      `cfg(not(debug_assertions))` test) after the debug tests; paste the lines showing those tests ran
- [x] `git grep -n 'not(debug_assertions)' crates src-tauri` lists only tests that the new step runs (paste both)
- [x] Setting `ALLOW_HTTP = true` in crates/launcher-core/src/http.rs on a scratch copy makes `scripts/gate.sh full`
      fail (paste the failing line), then the copy is discarded
- [x] `scripts/gate.sh fast` is unchanged and its time is not affected
- [x] `scripts/gate.sh full` passes on main; CI's run time increase is stated

## Out of scope
- Any change under crates/ or src-tauri/ other than marking download tests debug-only.

## Context
- Found in the reviews of T-002, T-009 and T-010: release-only tests (e.g. `release_build_refuses_plain_http_even_when_allowed`,
  `release_build_ignores_memory_override`) never run in the gate, so a regression of a debug-only switch passes CI.
- Release builds share sccache; a separate target dir is not needed (cargo keeps release artefacts in target/release).
- Use `BMAC_WDIO_PORT=4475` for any E2E run; the main checkout may run another gate at the same time.

## Log


- 2026-12-17 builder (backend-builder): `gate.sh full` runs release clippy (`-D warnings`) and
  `cargo test --release --workspace --exclude bmac-app`, and fails if src-tauri gains release-only code (which the
  exclusion would skip). Paths widened by the main session to download/tests.rs: the 16 tests that need the
  plain-http mock are debug-only, so no skip list is needed. Planted `ALLOW_HTTP = true` fails the full gate.
- 2026-12-17 reviewer: PASS; every debug-only test needs the override; CI runs `gate.sh full` on merge.
  Added time: under 1s warm, about 10-15s on the self-hosted runner when launcher-core changes (estimate).
- 2026-12-17 merged as 3dacbd6 via task-finish (rebase, full gate PASS, squash, push).
- Follow-up: no release-only test yet for the `BMAC_DATA_DIR` override in paths.rs.
