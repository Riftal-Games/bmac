---
id: T-101
title: List a profile's worlds with bmac content worlds
milestone: M5
area: backend
status: in_progress
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/src/paths.rs
  - crates/launcher-core/src/launch/mod.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/content.rs
---

## Goal
launcher-core lists the worlds in a profile's game data folder, newest played first, and `bmac content worlds`
prints them.

## Acceptance
- [ ] `cargo test -p launcher-core content::` passes, with temp-folder tests: worlds come from
      `<data dir>/profile-data/<profile id>/games/com.mojang/minecraftWorlds/<folder>/`, each as `{id, name,
      last_played, has_icon}`; `id` is the folder name; sorted by `last_played` newest first, then by name; a profile
      whose folders do not exist yet lists nothing; an unknown profile id is its own error.
- [ ] Each tested: `name` is the first line of `levelname.txt` (at most 4 KiB read, trimmed, `§` plus the next
      character removed, control characters dropped, cut to 100 characters), or the folder name when the file is
      missing, empty or not UTF-8; `last_played` is `level.dat`'s modification time in Unix seconds, or null without
      one; `has_icon` is whether `world_icon.jpeg` is a regular file.
- [ ] Each tested: entries whose name starts with `.`, files, and symbolic links are skipped; a `minecraftWorlds`,
      `com.mojang`, `games` or profile folder that is a symbolic link is an error, never followed.
- [ ] `bmac content worlds <profile id> [--json]` works against `BMAC_DATA_DIR` (CLI tests): one tab-separated line
      per world (id, name, last played as `YYYY-MM-DD HH:MM` UTC or `-`), or a JSON array of the four fields. No output
      holds a path.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Icons' bytes (T-105), packs (T-104), import (T-110), delete (T-113). A world's size on disk (a folder walk; the
  mockup's Size column waits). Parsing `level.dat` (NBT).

## Context
- Folder layout, checked on this Mac on 2026-12-21 against a world 1.26.71.1 made under bmac:
  `profile-data/p2/games/com.mojang/minecraftWorlds/<id>/` holds `levelname.txt`, `level.dat`, `level.dat_old`, `db/`,
  `world_behavior_packs.json`, `world_resource_packs.json`. That world has no `world_icon.jpeg`, so a missing icon is
  normal, not an error. World folder names are the game's own ids (such as 12 base64 characters ending in `=`).
- The profile data folder is built in `launch::plan` from a private `PROFILE_DATA_DIR` (launch/mod.rs:125, 531). Add
  `paths::profile_data_dir(data_dir, profile_id)` and make the launch use it, so the two can never disagree.
- Look the profile up the way `launch` does (`profiles::list`, launch/mod.rs:417); map its errors into the new
  `ContentError`.
- "Newest played first" uses `level.dat`'s mtime because the game rewrites it on every save; reading `LastPlayed`
  from the NBT would be exact but needs a parser. Record this in the module docs.
- `world_icon.jpeg` is solid magenta on 1.26.71.1 today (T-100); bmac shows it as it is.
- Names come from files any pack or world author wrote, and reach the UI, hence the cleaning rules.

## Log
