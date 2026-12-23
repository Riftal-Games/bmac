---
id: T-134
title: Duplicate a profile's settings with bmac profiles duplicate
milestone: M2
area: backend
status: done
depends_on: [T-131]
e2e: false
paths:
  - crates/launcher-core/src/profiles/**
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
---

## Goal
`bmac profiles duplicate <id>` makes a new profile with the same game version and window size.

## Acceptance
- [ ] `cargo test -p launcher-core profiles::` passes with: the copy comes last in the list, has a fresh id and the name
      "<name> copy", cut to stay within 40 characters and still a name the checks accept; the source profile is
      unchanged.
- [ ] An unknown id is refused and the file is left byte for byte. Test.
- [ ] `bmac profiles duplicate <id>` prints the new profile's line, as `profiles create` does.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Worlds, packs and game options (T-157), so the new profile starts empty until then. The Tauri command (T-135) and UI
  (T-136).

## Context
- `create` and `checked_name` in profiles/mod.rs. After T-131 for the window size.
- Run `bmac` from this task only as a debug build with `BMAC_DATA_DIR` set to a test data folder, never on the real
  one.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, nine mutations caught. Two duplicates at the same moment can be given the same id, as two creates already could; T-157 now has to rule that out before it copies worlds.
