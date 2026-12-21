---
id: T-104
title: List a profile's installed packs with bmac content packs
milestone: M5
area: backend
status: done
depends_on: [T-101]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/content.rs
  - docs/upstream/client-cli.md
---

## Goal
launcher-core lists the packs installed in a profile's game data folder, each named from its `manifest.json`, and
`bmac content packs` prints them.

## Acceptance
- [x] `cargo test -p launcher-core content::` passes, with temp-folder tests: packs come from
      `games/com.mojang/resource_packs/<folder>/` (kind `resource_pack`) and `games/com.mojang/behavior_packs/<folder>/`
      (kind `behavior_pack`), each as `{kind, id, name, uuid, version, has_icon}`, sorted by name; skipping rules as
      T-101 (dot entries, files, links; a linked kind folder is an error).
- [x] Manifest reading, each tested: `header.name`, `header.uuid`, `header.version` as `[1,2,0]` or `"1.2.0"` (shown
      `1.2.0`, null if neither); `//` and `/* */` comments outside strings are accepted; a name that is a key such as
      `pack.name` is looked up in `texts/en_US.lang` (`key=value` lines, at most 256 KiB read, text after a tab and `#`
      dropped); names cleaned as T-101; at most 1 MiB of manifest read. A missing or unreadable manifest still lists
      the pack under its folder name with null uuid and version.
- [x] `has_icon` is whether `pack_icon.png` is a regular file. Test.
- [x] `bmac content packs <profile id> [--json]` (CLI tests): tab-separated kind, id, name, version or `-`; or JSON. No
      output holds a path. The folder names are recorded in docs/upstream/client-cli.md's data folder table, with the
      evidence below.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- `development_resource_packs/` and `development_behavior_packs/` (creators' folders; bmac neither lists nor writes
  them). `skin_packs/`, `world_templates/`. Packs embedded inside a world's folder. Which worlds use a pack. Pairing a
  behaviour pack with its resource pack.

## Context
- Folder names: `resource_packs` and `behavior_packs` appear as plain strings in 1.26.71.1's
  `lib/arm64-v8a/libminecraftpe.so` (string search on 2026-12-21, next to `system_resource_packs`,
  `system_behavior_packs`, `development_resource_packs`, `development_behavior_packs`, `minecraftWorlds/`);
  docs/upstream/client-cli.md already lists `resource_packs/` under `games/com.mojang/` from upstream's source. Not
  yet seen on this Mac: the folders do not exist in the one profile data folder here, because nothing has been
  imported. That the game picks up a pack placed there is checked by hand after T-116 (see T-111 Context).
- The Add-ons tab shows behaviour packs and the Resource packs tab shows resource packs (T-108). An add-on made of both
  shows in both tabs for now.
- The manifest parse reuses serde_json after comment stripping; it is shared with import (T-111), so keep it in its own
  file (`content/manifest.rs`) with a function that takes bytes.

## Log
7c1ea81 Start T-104
Builder (cb16f04): `content/manifest.rs` parses bytes (name, uuid, version as array or string, comments, BOM) and looks names up in `texts/en_US.lang`; `content::packs` and `bmac content packs [--json]`. T-101's walk is shared through `content_folder` / `folders` / `read_start`. Extra choices: equal names sort resource pack, behaviour pack, then id; uuid and version are cleaned like names and empty becomes null; `read_name` counts a file as cut only past 4 KiB; `ContentError::Read` says "could not read the profile's game data". launcher-core content:: 47 passed, launcher-cli content 10 passed, fast gate PASS.
Review: PASS. Nits left for later: when en_US.lang repeats a key the first wins, and which one the game uses is unchecked (note it in docs/upstream once T-116 can show it); a manifest cut at 1 MiB is still parsed rather than dropped.
9eff18b Merged. Full gate PASS (wdio 2+19+8+15, 4 spec files).
