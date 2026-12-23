---
id: T-158
title: Delete a profile's worlds and game data when asked to
milestone: M2
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/profiles/**
  - crates/launcher-core/src/paths.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
  - src-tauri/src/profiles.rs
  - src-tauri/src/profiles/tests.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/tests.rs
---

## Goal
Deleting a profile can also remove everything bmac keeps for that profile on disk.

## Acceptance
- [ ] `bmac profiles delete <id> --with-data` removes the profile and its data folder, logs and cache. Every other
      profile's files, the game versions and the launch files stay byte for byte. Without the flag the command does
      what it does today. Tests.
- [ ] It refuses while the profile's game runs, and no game can start while it deletes. The last profile is still
      refused, with its data untouched. Tests.
- [ ] A linked folder is never followed, and nothing outside the data folder is removed. A profile that never ran
      deletes without an error. Tests.
- [ ] The Tauri command `profiles_delete` takes the same choice. Called as today, it leaves the data on disk. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The UI (T-159). Data left by profiles deleted earlier. A way to undo.

## Context
- Decided (Nasir, 2026-12-23): deleting a profile deletes its worlds too, with a clear warning first. The app must not
  delete worlds before that warning exists, so the default stays as it is until T-159.
- A crash halfway must not leave a listed profile without its worlds, so the profile list is written before the data is
  set aside and removed. Say in the report what each crash point leaves.
- `launch::claim` gives the running-game rule. Paths: `paths::profile_data_dir` and its neighbours in paths.rs.
- Run `bmac` from this task only as a debug build with `BMAC_DATA_DIR` set to a test data folder with made-up data.
- Since T-157 every change to `profiles.json` runs under the profiles lock, and a duplicate holds `launch::claim` while
  it copies. Take the two in the same order, claim first. A duplicate of the profile being deleted must end in a clean
  refusal on one side, never in a copy without worlds.
- Files locked in Finder, links and a leftover from a killed delete: content/archive/mod.rs and content/copy.rs handle
  them for a duplicate's temp folder. `aside-*` folders that T-157 sets aside stay out of reach.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS twice; 612 random kills, no listed profile lost a file. The app still keeps the data until T-159. A kill in the moment between the list and the moves leaves files that nothing removes. The rest is in T-161.
