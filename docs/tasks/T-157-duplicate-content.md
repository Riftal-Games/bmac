---
id: T-157
title: Copy a profile's worlds, packs and game options into its duplicate
milestone: M2
area: backend
status: done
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
- [ ] Duplicates and creates that run at the same time never share an id or a data folder: each one that reports
      success is in the list, with only its own worlds. Test, across processes and across threads of one process.
- [ ] In a test data folder, the duplicate of a profile with a real world opens that world in 1.26.71.1.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The Tauri command (T-135) and UI (T-136). Logs and the game's cache. Copying the Xbox sign-in: the player signs in
  once in the new profile.

## Context
- Where the Xbox sign-in is kept: docs/upstream/xbox-sign-in.md, "Where XAL keeps state". The exact file names are
  not known, so the copy lists what it takes instead of what it leaves out. Check the key names in a real
  `options.txt`, never pasting values, for anything tied to an account.
- Folder names: crates/launcher-core/src/content/mod.rs. `launch::claim`, held for the whole copy, gives the running
  rule. Paths: `paths::profile_data_dir`. Ids are never reused while
  `profiles.json` survives (profiles/mod.rs), so a folder already there for the new id belongs to no listed profile.
  It can still hold worlds and an Xbox sign-in: move it aside, never delete it or show it in the new profile.
- Today `change` reads and writes `profiles.json` without a lock: 20 `bmac profiles duplicate` at once all exited 0,
  printed p4 or p5, and left two profiles (T-134's review). Read the next id under the lock that is held until the
  profile is written. `launch::claim` covers one data folder across processes, but refuses while any game runs, which
  `profiles create` must not.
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

Build (Opus 5.6), review (Fable 5.2): PASS, then PASS again after a second commit for locked files, a folder that cannot be moved aside, a 10 second limit on the profiles lock, development packs and four more sign-in lines. A real world opens from the duplicate in 1.26.71.1. A duplicate's first start shows Minecraft's sign-in page. Not checked with a signed-in profile or a Marketplace world. Accepted: a hard link that someone puts into a hidden .duplicate-* folder can lose its Finder lock.
