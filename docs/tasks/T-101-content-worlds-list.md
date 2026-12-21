---
id: T-101
title: List a profile's worlds with bmac content worlds
milestone: M5
area: backend
status: done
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
- 2026-12-21 Builder (efa4099): `content::worlds` and `bmac content worlds <profile> [--json]`; launch's data folder
  now comes from `paths::profile_data_dir`. 19 core tests, 5 CLI tests; gate fast PASS. Choices beyond the task:
  a linked `profile-data` folder is refused too; world folders with non-UTF-8 or control-character names are
  skipped; `levelname.txt` opened with O_NOFOLLOW|O_NONBLOCK and must be a regular file.
- Review PASS with 4 nits. Fixed before merge: names drop bidi embeddings, overrides and isolates, line and
  paragraph separators and other invisible format characters (71d9002), but keep U+200C/U+200D, as profile names do
  (3b876f8). Left for later: `civil_from_days` duplicated from `launch/log.rs` (merge into one time module when a
  task touches log.rs); any error reading profiles.json maps to UnknownProfile, as in launch (map only NotFound, in
  both); the folder link checks are check-then-open, not openat (low risk, attacker would need write access to the
  data folder).
- Merged 28b2421 (squash), full gate PASS: wdio 2+19+8+15 passing, 4 spec files.
