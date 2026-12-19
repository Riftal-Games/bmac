---
id: T-061
title: Let debug builds start a stand-in game client for tests
milestone: M1
area: backend
status: done
depends_on: [T-059]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-core/examples/fake_game.rs
  - crates/launcher-cli/tests/launch.rs
  - crates/launcher-core/Cargo.toml
  - Cargo.lock
---

## Goal
With `BMAC_GAME_CLIENT` set, a debug build starts that program in place of the engine. The app, E2E specs and the
smoke script can then run Play, the log and Stop without the game or its files. A release build ignores the
variable.

## Acceptance
- [ ] With `BMAC_GAME_CLIENT=<path>` in a debug build, the launch starts that program directly, with the same
      arguments, environment, log file and running record. `check` answers ready for an installed version without
      looking at the engine, recipe or launch files. Tests.
- [ ] A release build ignores the variable. Add a `cfg(not(debug_assertions))` test, which the full gate's release
      tests run (T-025).
- [ ] `crates/launcher-core/examples/fake_game.rs` prints `Loaded Minecraft library` and
      `[GL] Version: OpenGL ES 3.1 (stand-in)`, then one line a second until SIGTERM, then exits 0.
      `FAKE_GAME_EXIT=<code>` makes it exit with that code after its first lines, `FAKE_GAME_IGNORE_TERM=1`
      makes it ignore SIGTERM, and `FAKE_GAME_SILENT=1` makes it print nothing. A crates/launcher-cli test runs
      `bmac launch` against it.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Wiring it into wdio (T-068) or the smoke script (T-067).

## Context
- Follow endpoints.rs and paths.rs: overrides only when `cfg!(debug_assertions)`, with the value passed in so tests
  can check both behaviours. Follow examples/mock_google.rs for an example the E2E build runs.
- Start the stand-in without the helper bundle: `gamebundle::ensure` needs `mcpelauncher-webview` beside the client.
- The socket-length refusal from T-055 is for the real client only. E2E data folders sit under the long temp
  folder path.

## Log
- 2026-12-19 Paths widened: launcher-core gets `signal-hook` as a dev-dependency (already in the workspace via
  T-056, MIT OR Apache-2.0) so `examples/fake_game.rs` can handle SIGTERM without unsafe code.

## Result
Merged b497c72 (2026-12-19), full gate PASS. Debug-only `BMAC_GAME_CLIENT` runs a compiled stand-in (scripts refused)
with argv[0] set to the bundle executable, checking only profile, installed version and running game.
`examples/fake_game.rs` prints the two startup lines, ticks, and exits 0 on SIGTERM; `FAKE_GAME_EXIT`,
`FAKE_GAME_IGNORE_TERM`, `FAKE_GAME_SILENT`. Also fixed two flaky timing tests from T-056 and T-058. New errors for
T-062 to map: `RelativeGameClient`, `GameClientNotExecutable`, `GameClientIsScript`.
