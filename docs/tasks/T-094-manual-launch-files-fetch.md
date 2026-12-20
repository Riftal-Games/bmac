---
id: T-094
title: Point the developer manual at bmac launch-files fetch
milestone: M3b
area: docs
status: in_progress
depends_on: [T-082, T-086]
e2e: false
paths:
  - crates/launcher-core/src/launch/mod.rs
  - docs/manual/M1-launch-files.md
---

## Goal
A developer on any Mac fills the launch-files folder with one command that fetches every file by hash, and nothing
on the page copies from an installed upstream launcher or a spike's scratch folder.

## Acceptance
- [ ] The steps are: build the engine, sign in to Google with your own account that owns the game,
      `just bmac launch-files fetch`, then `just bmac launch <id> --check` printing `ready`. Each step says what it
      downloads and from where (upstream's `mvk-angle.zip`, Microsoft's PlayFab release, the Riftal-Games mod
      release, the one library from 1.26.0.2 through Google Play).
- [ ] No step copies from `/Applications/...`, `<scratch>` or an installed 1.26.0.2. The sha256 table matches the
      recipe (the mod's release hash, the substitute's new path).
- [ ] The page says others may run it (ADR-015 decision 6), that nothing from it goes into a repository, and how to
      undo it. No personal path or name.
- [ ] Live, run by the main session: the page followed on a temp `BMAC_DATA_DIR` ends with `ready` (paste the last
      lines).
- [ ] `git diff --stat main...HEAD` lists only the page.

## Out of scope
- Code. Other versions' launch files.

## Context
- ADR-015 decision 6: graphics files come from upstream's zip by hash, never copied from an installed launcher.
- T-085 already moved the substitute's path on this page; T-086 changed the launch refusal to name the command.

## Log
- 2026-12-19 From T-082: also update the mod rows (bmac-1, e86e24c3…, 1,002,672 bytes) and the `WrongBuild` doc in crates/launcher-core/src/launch/mod.rs ("not an arm64 ELF"); paths widened to that file.
