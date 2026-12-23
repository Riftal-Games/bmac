---
id: T-161
title: Look for the profile again after a launch or import has waited
milestone: M2
area: backend
status: done
depends_on: [T-158]
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-core/src/content/**
  - crates/launcher-core/src/profiles/**
  - crates/launcher-cli/tests/**
---

## Goal
A launch or an import that overlaps a profile's delete never starts that profile's game or makes its folders again.

## Acceptance
- [ ] A launch that waited for a delete of its profile ends with the error for an unknown profile. No game starts and
      no folder of that profile is made. Tests, for a delete with and without data.
- [ ] A launch that waited uses the profile as it is after the wait, for example its version and window size. Tests.
- [ ] An import that overlaps a delete of its profile either finishes before the delete or is refused, and leaves no
      folder of the deleted profile. Tests.
- [ ] A launch or import that overlaps nothing behaves as before.
- [ ] A delete with data ends after a fixed number of permission rounds, does not remove anything on another volume
      mounted inside the profile, and treats a leftover that Finder gave a `.DS_Store` file as a leftover. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The UI. The order of steps inside a delete (T-158).

## Context
- Found while building T-158: `begin_after` in launch/mod.rs checks the profile before it waits for the claim and not
  after. `bmac launch` queued behind a delete then started the stand-in game for the deleted profile, with new, empty
  folders. No worlds were lost.
- content/import.rs looks for the profile only at its start. From reading, not reproduced: it can then make
  `profile-data/<id>` again for a profile deleted meanwhile.
- launch/mod.rs has its own `"game-cache"` beside `paths::GAME_CACHE_DIR`; use the one in paths.rs.
- Lock order: the claim first, then the profiles lock.
- From T-158's second review: the permission loop in profiles/delete.rs has no upper bound (a mutation made it spin with
  the claim held), and a volume mounted inside the profile's folder is emptied.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS twice. A delete is refused while another volume is mounted in the profile. A delete without data that lands after a launch's last look can still let the game start with empty folders; the app stops using that delete with T-159. Ctrl+C in bmac launch is heeded only once a wait ends, as before.
