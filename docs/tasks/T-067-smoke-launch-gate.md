---
id: T-067
title: Run the smoke launch in the full gate
milestone: M1
area: infra
status: done
depends_on: [T-059, T-061]
e2e: false
paths:
  - scripts/smoke-launch.sh
  - scripts/gate.sh
  - justfile
---

## Goal
With `BMAC_SMOKE_PROFILE` set to a profile id, `scripts/gate.sh full` starts that profile's game through
`bmac launch`, waits for proof that it rendered, and stops it. Without the variable it prints SKIP, as today.

## Acceptance
- [ ] `scripts/smoke-launch.sh` runs `bmac launch "$BMAC_SMOKE_PROFILE" --check` first and fails with its reason
      unless it prints `ready`. It then starts `bmac launch` in the background and waits up to 90 s
      (`BMAC_SMOKE_TIMEOUT` overrides) for `Loaded Minecraft library` and an `OpenGL ES 3.1` line. It then sends
      SIGTERM to `bmac launch` and checks that the client is gone.
- [ ] A screenshot is taken with `screencapture -x` into a folder outside the repo, and its path is printed. When
      `screencapture` fails (no Screen Recording permission), it prints `SKIP screenshot` and the run still passes.
- [ ] On timeout it stops the game and exits non-zero. Shown with T-061's stand-in client set to print nothing
      (`BMAC_GAME_CLIENT`, `FAKE_GAME_SILENT=1`, `BMAC_SMOKE_TIMEOUT=5`), output pasted.
- [ ] Live, run by the main session: `BMAC_SMOKE_PROFILE=<1.26.71.1 profile> scripts/smoke-launch.sh` prints PASS
      (tail pasted). `scripts/gate.sh full` without the variable prints `SKIP smoke-launch: BMAC_SMOKE_PROFILE not
      set`.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Running the smoke launch in CI. The runner has no game or launch files.

## Context
- docs/PLAN.md M1 gives the target behaviour. `just smoke` and gate.sh still mention `BMAC_GAME_DIR`; switch both to
  `BMAC_SMOKE_PROFILE`.
- .claude/agents/e2e-tester.md and core-builder.md also mention `BMAC_GAME_DIR`. Agents do not edit .claude/. List
  those lines in your report for the main session.
- Use the built `target/debug/bmac`, signed like `just bmac` does, not `cargo run` per call.

## Log
- 2026-12-19 T-061: `fake_game` catches SIGTERM only after printing its first two lines (`Loaded Minecraft library`
  and the GL line); wait for them before sending a stop, or it ends by the signal instead of exit 0.

## Result
Merged 9fa8764 (2026-12-19), full gate PASS (smoke skipped without the variable). `BMAC_SMOKE_PROFILE=<id>
scripts/smoke-launch.sh` runs `--check`, launches, waits for `Loaded Minecraft library` and an OpenGL ES 3.1 line
(`BMAC_SMOKE_TIMEOUT`, default 90 s), stops with SIGTERM, requires exit 0 and the client gone; it cleans up on
HUP/INT/TERM and runs `bmac stop` only for its own client pid. Output goes to a folder under $TMPDIR. Live run by
the main session on p2 (1.26.71.1): "PASS smoke-launch: profile p2 rendered and stopped". The screenshot is skipped:
the agent shell has no Screen Recording permission.
