---
id: T-110
title: Import a .mcworld into a profile with bmac content import
milestone: M5
area: backend
status: in_progress
depends_on: [T-109]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/content.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/tests.rs
---

## Goal
`bmac content import <profile id> <file.mcworld>` adds the world to the profile's `minecraftWorlds/` as a new folder,
whole or not at all, and refuses while that profile's game runs.

## Acceptance
- [ ] `content::import(data_dir, profile_id, file) -> Result<Imported, ContentError>`, where `Imported` lists what was
      added (`kind`, `id`, `name`). A `.mcworld` (by extension, any case) whose `level.dat` is at the root, or inside
      one top folder, is unpacked (T-109) and renamed to `minecraftWorlds/<new id>`; missing folders are created. Tests.
- [ ] The new id is 12 characters from `A-Za-z0-9`, never an existing folder's; importing the same file twice gives two
      worlds. A zip without `level.dat`, a file that is not a zip, or another extension is `NotContent`. Tests.
- [ ] While `launch::running::running` names this profile's game, import is `Playing`, checked before unpacking and
      again right before the rename; another profile's game does not block it. Tests with a fake running record.
- [ ] CLI tests: `bmac content import` prints one line per added item (`world`, id, name, tab-separated) and exits 0;
      on refusal prints `bmac: <reason>` without a path and exits 1, leaving `minecraftWorlds/` unchanged.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- `.mcpack` and `.mcaddon` (T-111, T-112). Passing the file to a running game through the client's `file_handler`
  socket or `-ifp` (docs/upstream/client-cli.md): a later option, if importing while playing is wanted.

## Context
- Why refuse while the profile's game runs: the game reads its packs at start and holds an open world's LevelDB, and
  what it does with a folder that appears mid-run is not verified on 1.26.71.1. Stopping first is one click. The
  rename is atomic and adds a new folder, so a game that starts in the gap between the second check and the rename
  sees the world whole or not at all; no lock is taken, so the game check's polling never waits on an import.
- Worlds hold their own `behavior_packs/` and `resource_packs/` inside; they come along unchanged.
- Fixture worlds: a few bytes of `level.dat` and a `levelname.txt`, built by `content::fixture` (T-109). bmac does not
  parse `level.dat`.

## Log
Paths widened to src-tauri/src/ipc.rs and ipc/tests.rs: its match names every `ContentError` variant, so new ones do not compile without arms. T-110 maps them to `disk` as T-105 did; T-114 brings their kinds and replaces those arms.
