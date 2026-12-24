---
id: T-163
title: Treat a running record that disappears while it is read as no running game
milestone: M2
area: backend
status: in_progress
depends_on: [T-149]
e2e: false
paths:
  - crates/launcher-core/src/launch/running.rs
  - crates/launcher-core/src/launch/running/**
---

## Goal
Stopping a game never answers with a disk error because the game's record was removed while it was being read.

## Acceptance
- [ ] A record or stop request that is removed between the look at its path and the read counts as not there. A test
      that removes the file at exactly that point fails without the fix.
- [ ] A record that cannot be read for another reason, holds something else, or is a link is refused as before. Tests.
- [ ] `game::tests::stop_reaches_a_game_another_launch_started` in src-tauri passes 50 times in a row while the Mac is
      busy (count pasted).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- How a stop signals the game, and the lock around the record.

## Context
- `read_json` in running.rs looks at the path with `symlink_metadata` and then calls `fs::read`. Only the first maps
  `NotFound` to none. `running` reads without the lock, and a stop asks it every 50 ms while the owner's `clear`
  removes the record.
- Seen once: the src-tauri test above answered `Err(Disk)` during a fast gate on a busy Mac. That this race was the
  cause is from reading the code. `ps` failing under load would give the same answer, so look at which one it is.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, waits for its merge. The cause is the race the task names: a failing ps gives another error. The record is opened in one step, so a removed one means no game and a link is refused at the open. Known and unchanged: a named pipe in the record's place would block the read.
