---
id: T-113
title: Delete a world or pack from a profile with bmac content delete
milestone: M5
area: backend
status: todo
depends_on: [T-110]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/content.rs
---

## Goal
`bmac content delete <profile id> <world|resource-pack|behavior-pack> <id>` removes that world or pack folder, and
refuses while that profile's game runs.

## Acceptance
- [ ] `content::delete(data_dir, profile_id, kind, id)` checks `id` as T-105 does (`UnknownItem` otherwise), renames
      the folder to `<profile data folder>/.delete-<random>/` (outside `games/`), then removes it. The game folders
      never hold a half-deleted world. Tests.
- [ ] A link at the item's path is `UnknownItem` (lists skip links, so the app never offers one) and it and its target
      are untouched; a linked ancestor folder is refused. Tests.
- [ ] `Playing` while this profile's game runs, checked right before the rename; leftover `.delete-*` folders are
      removed by the next import or delete. Tests.
- [ ] CLI tests: `bmac content delete` prints `deleted` and exits 0; an unknown id prints `bmac: <reason>` and exits 1.
      The CLI asks for no confirmation (the app does).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Backups before deleting (the mockup's Back up; a later task). Removing a pack from the worlds that list it in
  `world_*_packs.json`: the game reports a missing pack for such a world and carries on.

## Context
- PLAN.md's human checkpoint "anything that deletes data outside the repo" is met by the player's own confirmation in
  the app (T-117); agents' tests only delete inside temp folders.

## Log
From T-105 review: `item_folder` checks the item folder with symlink_metadata and returns a PathBuf, so a folder swapped for a link after the check is followed by later path lookups (O_NOFOLLOW guards only the last part). Hold a folder handle (O_DIRECTORY|O_NOFOLLOW, then openat or rename relative to it) for delete.
