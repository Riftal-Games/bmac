---
id: T-136
title: Duplicate a profile from its options menu
milestone: M2
area: ui
status: done
depends_on: [T-135, T-133]
e2e: true
paths:
  - ui/src/ipc/profiles.ts
  - ui/src/ipc/profiles.test.ts
  - ui/src/library/**
  - e2e/**
---

## Goal
The profile's options menu has Duplicate, which makes the copy and selects it.

## Acceptance
- [ ] `profilesDuplicate(id): Promise<Profile>`, rejections as a `ProfileErrorKind`. Tests.
- [ ] Duplicate sits between Rename and Delete. It calls at once, with no dialog; the new profile appears in the
      sidebar and is selected, with focus on its options button. A second press while the call runs does nothing. Tests.
- [ ] While any profile's game runs, Duplicate is off with "Stop the game first", as Delete is. Tests.
- [ ] While a duplicate runs, Play is off in every profile, with a reason the player can see: the backend would start the
      game only after the copy, without saying why it waits. Tests.
- [ ] A failure shows one line in the profile header saying what to do; a profile already gone is dropped from the
      list. Tests.
- [ ] `scripts/gate.sh fast` passes. E2E: a profile with a made-up world is duplicated and the copy lists that world.

## Out of scope
- Choosing what is copied. A progress bar.

## Context
- After T-133 because both change ProfileOptions.tsx. The header's failure line for Delete is the pattern
  (`deleteFailure` in profileText.ts).
- A large profile takes seconds (5 GB in 32,505 files: 6 to 8 s), so the menu item needs a busy state the player can see.
- `ProfileErrorKind` in ui/src/ipc/profiles.ts needs `playing`, `folder_unwritable`, `no_space`, `changed` and
  `uncopyable`; `unusable` can come back too, as from every profile command. `changed` means try again. `uncopyable`
  means that the profile's data, or a folder or file in it, is a link or a special file; do not name worlds or packs.
- The core refuses a duplicate while any profile's game runs (T-157), unlike Delete.

## Log

Build (Sonnet 5.6), review (Opus 5.6): PASS twice; Delete is off for a profile while it is copied, so that nobody loses both. E2E: PASS, 4 of 4 full runs.
