---
id: T-097
title: Treat a game process group left only with zombies as stopped
milestone: M3b
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/launch/game.rs
  - crates/launcher-core/src/launch/game/**
---

## Goal
Stopping the game never reports an error when the game did stop. On macOS `kill(-pgid)` answers EPERM, not ESRCH,
when every process left in the group is a zombie, and `signal()` in launch/game.rs passes only ESRCH.

## Acceptance
- [x] A test reaps a group leader while an orphaned zombie member is still in the group, then signals the group: the
      stop ends as stopped, not as an io error. It fails before the change.
- [x] `signal()` accepts EPERM only where the group is known to hold no live process (for example after the client
      is reaped with a stop under way), so a real permission error still surfaces. A test for that case too.
- [x] `a_stop_from_another_thread_ends_the_wait_with_stopped` passes 50 runs in a row in release under load (say
      `yes > /dev/null` on every core); paste the count and how the load was made, then stop the load.
- [x] `scripts/gate.sh fast` passes.

## Context
- Seen once in T-043's full gate under load: `game.stop()` returned `Os { code: 1, kind: PermissionDenied }` at
  game/tests.rs:220. The T-043 reviewer reproduced XNU's EPERM for a zombie-only group with a fork/setpgid probe.
- Race: stop() sends TERM; `sh` and its `sleep` die; `step()` reaps `sh` and sends KILL to the group; the orphaned
  `sleep` is a zombie not yet reaped by launchd, so `killpg` answers EPERM. The same window sits between a `try_wait`
  that returns None and the TERM or KILL after it.
- Cost to players: `game_stop` can show an error though the game stopped.

## Log
- 2026-12-21 Builder: `settle(sent, client_exited)`; `client_exited` reads `state.outcome`, else `waitid` with NOWAIT so
  the zombie client keeps its pid until the reap. The zombie test uses a child of the test, not an orphan, so it is
  deterministic. Review PASS: a live client can't get EPERM in practice (same real uid, no sandbox); every `signal`
  caller holds the state lock; no new pid-reuse window. 50/50 under 12 `yes` loads. Untested: a kernel EPERM from a
  live member (needs root). The review's load runs found `a_stop_kills_what_the_client_left_behind_when_it_quit`
  failing once in 50: T-099.

## Result
Merged 4b48c69 (2026-12-21), full gate PASS. A stop whose signal finds only zombies in the game's group ends as
Stopped; EPERM while the client runs is still an error.
