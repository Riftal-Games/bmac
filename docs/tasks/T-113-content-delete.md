---
id: T-113
title: Delete a world or pack from a profile with bmac content delete
milestone: M5
area: backend
status: done
depends_on: [T-110]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/content.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/tests.rs
---

## Goal
`bmac content delete <profile id> <world|resource-pack|behavior-pack> <id>` removes that world or pack folder, and
refuses while that profile's game runs.

## Acceptance
- [x] `content::delete(data_dir, profile_id, kind, id)` checks `id` as T-105 does (`UnknownItem` otherwise), renames
      the folder to `<profile data folder>/.delete-<random>/` (outside `games/`), then removes it. The game folders
      never hold a half-deleted world. Tests.
- [x] A link at the item's path is `UnknownItem` (lists skip links, so the app never offers one) and it and its target
      are untouched; a linked ancestor folder is refused. Tests.
- [x] `Playing` while this profile's game runs, checked right before the rename; leftover `.delete-*` folders are
      removed by the next import or delete. Tests.
- [x] CLI tests: `bmac content delete` prints `deleted` and exits 0; an unknown id prints `bmac: <reason>` and exits 1.
      The CLI asks for no confirmation (the app does).
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Backups before deleting (the mockup's Back up; a later task). Removing a pack from the worlds that list it in
  `world_*_packs.json`: the game reports a missing pack for such a world and carries on.

## Context
- PLAN.md's human checkpoint "anything that deletes data outside the repo" is met by the player's own confirmation in
  the app (T-117); agents' tests only delete inside temp folders.

## Log
From T-105 review: `item_folder` checks the item folder with symlink_metadata and returns a PathBuf, so a folder swapped for a link after the check is followed by later path lookups (O_NOFOLLOW guards only the last part). Hold a folder handle (O_DIRECTORY|O_NOFOLLOW, then openat or rename relative to it) for delete.
From T-111: imports hold a lock on the pack folder from finding the packs to the last rename, and `.import-*` folders are locked while in use so a clean-up skips them. Delete needs the same: it must not take a pack from under an import, and `.delete-*` clean-up must not touch one in use. Built beside T-112, which changes content/import/**; ipc.rs only if a new variant needs a `disk` arm.
Builder (cff2fa5; Opus 5.6): `content::delete` opens every folder on the way without following links, renames through those handles, and compares what was moved with what was checked; anything else is put back. It takes the import's lock on the item's folder. 60 deletes of a 1,500-file world with random kills never left it partly deleted. Accepted: files that can't be removed stay in `.delete-*` for the next delete or import; an item swapped in just before the rename is lost if bmac is also killed before the comparison, or if both putting it back and setting it aside fail.
Review (Fable 5.2): PASS. 24 odd ids and thousands of link swaps in four places deleted nothing but the item named; 70 deletes with random kills left none partly deleted; one of 8 deletes at once wins. Accepted: clean-up goes by name, so any unlocked `.delete-*` or `.import-*` folder in a profile's data folder is removed, whoever made it; with the profile folder itself swapped for a link mid-delete, empty `.delete-*` folders can appear in the other profile.
5407537 Merged. Full gate PASS.
