---
id: T-137
title: Delete an installed game version with bmac versions delete
milestone: M5
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/installed/**
  - crates/launcher-core/src/install/mod.rs
  - crates/launcher-core/src/launch/mod.rs
  - docs/manual/M1-launch-files.md
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
---

## Goal
`bmac versions delete <name>` removes an installed game version from the disk.

## Acceptance
- [ ] `cargo test -p launcher-core installed::` passes with: the version's folder and its `game-run/<name>` folder are
      gone; other versions, launch files, profiles and worlds are untouched; an unknown name and a name that is not a
      plain folder name are refused.
- [ ] It refuses while a game runs, and no game can start while it deletes. Tests.
- [ ] A linked version folder is refused, and nothing outside the data folder is ever removed. Tests.
- [ ] After a delete in a test data folder, `bmac versions installed` does not list the version and `bmac launch <id>
      --check` on a profile that uses it says it is not installed. The manual's Undo gives this command in place of
      "bmac has no command that removes a version".
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The Tauri command (T-138) and UI (T-139). Showing how much space a version takes. Changing the profiles that use the
  version: their header already offers Download.

## Context
- No command removes a version today; docs/manual/M1-launch-files.md ("Undo") tells the reader to use the Trash.
- Run `bmac versions delete` from this task only as a debug build with `BMAC_DATA_DIR` set to a test data folder with
  made-up or copied versions. On the real folder it would delete a 1 GB download.
- A version is about 1.2 GB on disk (ADR-013, "Disk cost").
- Holding `launch::claim` for the whole delete gives the running-game rule: it refuses while a game runs and keeps
  others from starting. `make_room` in install/mod.rs renames a folder aside before deleting it, so a crash halfway
  never leaves half a version under its name, and a later install cleans up the leftover by its `EXTRACT_PREFIX` name.
  Both are private there, as is `RUN_DIR` (`game-run`) in launch/mod.rs.
- The `libmaesdk.so` substitute lives in launch-files, not in a version folder (T-085), so deleting 1.26.0.2 does not
  affect 1.26.71.1.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS. Links at every level, odd names, two deletes at once and a kill halfway never removed anything outside the version's two folders. Follow-up T-160: a killed delete leaves its files in a hidden folder. Full gate PASS.
