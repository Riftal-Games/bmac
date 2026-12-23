---
id: T-157
title: Copy a profile's worlds, packs and game options into its duplicate
milestone: M2
area: backend
status: todo
depends_on: [T-134]
e2e: false
paths:
  - crates/launcher-core/src/profiles/**
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
---

## Goal
A profile made with `bmac profiles duplicate` starts with the source's worlds, packs and game options.

## Acceptance
- [ ] Only named items are copied from the profile's data folder: the world and pack folders the content module lists,
      and `minecraftpe/options.txt`. A test puts files elsewhere in `profile-data/<id>` and finds none in the copy,
      because the Xbox sign-in lives there. The source stays byte for byte.
- [ ] It refuses while the source profile's game runs, and no game can start while it copies. A link inside the source
      is not followed. Tests.
- [ ] A copy that fails halfway leaves no new profile in the list and no folder behind. A profile with no data folder
      yet duplicates as T-134 did. A leftover folder for the next id stops neither a duplicate nor a new profile, and
      neither shows its worlds. Tests.
- [ ] In a test data folder, the duplicate of a profile with a real world opens that world in 1.26.71.1.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The Tauri command (T-135) and UI (T-136). Logs and the game's cache. Copying the Xbox sign-in: the player signs in
  once in the new profile.

## Context
- Before this task starts, the main session asks Nasir whether a duplicate copies the worlds. Copying them is the
  planner's default, not his decision. If he says no, worlds leave the list and check 4 uses a pack.
- Where the Xbox sign-in is kept: docs/upstream/xbox-sign-in.md, "Where XAL keeps state". The exact file names are
  not known, so the copy lists what it takes instead of what it leaves out. Check the key names in a real
  `options.txt`, never pasting values, for anything tied to an account.
- Folder names: crates/launcher-core/src/content/mod.rs. `launch::claim`, held for the whole copy, gives the running
  rule. Paths: `paths::profile_data_dir`. Ids are never reused (profiles/mod.rs), so a folder already there
  for the new id belongs to no profile.
- Order: copy into a temp folder, rename it into place, then write the profile. A crash between the last two steps
  leaves such a folder. Move it aside, for `profiles create` as well, so that it neither blocks every later duplicate
  nor gives a new profile its worlds.
- The real launch and every `bmac` run of this task: a debug build with `BMAC_DATA_DIR` set to a test data folder
  (absolute path of at most 63 bytes) that holds copies (`cp -cR`) of the real `versions/1.26.71.1` and
  `launch-files`, its own profiles and a throwaway world. Never the real data folder.
- A launch from a test data folder repoints a link in the shared engine cache (`link_angle`). Do not run one while a
  game runs from the real data folder, or set `BMAC_CORE_CACHE` to a scratch copy of the engine.
- Answered (Nasir, 2026-12-23): a duplicate copies the worlds, packs and game options, not the Xbox sign-in.

## Log
