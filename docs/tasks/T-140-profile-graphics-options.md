---
id: T-140
title: Set a profile's graphics options with bmac profiles set-graphics
milestone: M2
area: backend
status: dropped
depends_on: [S-18, T-131]
e2e: false
paths:
  - crates/launcher-core/src/profiles/**
  - crates/launcher-core/src/launch/**
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
  - src-tauri/src/profiles/tests.rs
  - src-tauri/src/content/tests.rs
---

## Goal
`bmac profiles set-graphics <id>` sets the options ADR-018 offers, which the profile's next game start uses.

## Acceptance
- [ ] Each option ADR-018 offers can be set, cleared and read back from the CLI; `--help` lists those and no others.
- [ ] Setting one keeps every other line of the file it lives in, including keys bmac does not know. A missing file is
      created; a linked file is refused; setting is refused while that profile's game runs. Tests.
- [ ] If ADR-018 keeps the values in `profiles.json`, the schema is bumped and schema 1 and 2 files are read with
      nothing lost. Tests.
- [ ] In a test data folder, a real launch of 1.26.71.1 shows each option on and off (one line of evidence each).
      `shasum` of the real `profiles.json` is the same before and after the task.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Options ADR-018 drops. The Tauri command (T-141) and UI (T-142).

## Context
- ADR-018 decides where each value is kept and when it is written. If it offers no option, the main session closes
  T-140, T-141 and T-142.
- After T-131, whose schema 2 this builds on. The two src-tauri test files change only if the schema is bumped again.
- Every `bmac` run of this task, `set-graphics` and the smoke launch included, is a debug build with `BMAC_DATA_DIR`
  set to a test data folder (absolute path of at most 63 bytes) that holds copies (`cp -cR`) of the real
  `versions/1.26.71.1` and `launch-files` and its own profiles. An unmerged build must never write the real
  `profiles.json`: every build from main refuses a newer schema. Run no release build: it ignores `BMAC_DATA_DIR`.
  Leave `HOME` alone: the engine cache is found through it.
- A launch from a test data folder repoints a link in the shared engine cache (`link_angle`). Do not run one while a
  game runs from the real data folder, or set `BMAC_CORE_CACHE` to a scratch copy of the engine.
- ADR-018 leaves only full screen to offer, and that is Nasir's decision (its question 1, asked 2026-12-23). Do not start
  before his answer; with option A, T-140 to T-142 are dropped and T-152 no longer depends on T-142.

## Log

Dropped (Nasir, 2026-12-24): full screen stays with the green window button (ADR-018, option A).
