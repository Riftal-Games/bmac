---
id: T-025
title: Run the release-only tests in the full gate
milestone: M3a
area: infra
status: in_progress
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
- [ ] `scripts/gate.sh full` runs `cargo test --release --workspace` (or the narrower set that covers every
      `cfg(not(debug_assertions))` test) after the debug tests; paste the lines showing those tests ran
- [ ] `git grep -n 'not(debug_assertions)' crates src-tauri` lists only tests that the new step runs (paste both)
- [ ] Setting `ALLOW_HTTP = true` in crates/launcher-core/src/http.rs on a scratch copy makes `scripts/gate.sh full`
      fail (paste the failing line), then the copy is discarded
- [ ] `scripts/gate.sh fast` is unchanged and its time is not affected
- [ ] `scripts/gate.sh full` passes on main; CI's run time increase is stated

## Out of scope
- Any change under crates/ or src-tauri/.

## Context
- Found in the reviews of T-002, T-009 and T-010: release-only tests (e.g. `release_build_refuses_plain_http_even_when_allowed`,
  `release_build_ignores_memory_override`) never run in the gate, so a regression of a debug-only switch passes CI.
- Release builds share sccache; a separate target dir is not needed (cargo keeps release artefacts in target/release).
- Use `BMAC_WDIO_PORT=4475` for any E2E run; the main checkout may run another gate at the same time.

## Log
