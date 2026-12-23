---
id: T-160
title: Remove what an interrupted version delete left behind
milestone: M5
area: backend
status: done
depends_on: [T-137]
e2e: false
paths:
  - crates/launcher-core/src/installed/**
  - crates/launcher-core/src/install/**
  - crates/launcher-core/src/paths.rs
  - crates/launcher-cli/tests/**
---

## Goal
The disk space of a version whose delete was cut short is freed by the next delete of any version.

## Acceptance
- [ ] A `versions/.extract-*` folder left by a killed delete is removed by the next `bmac versions delete`, of the same
      name or another. A retry of the same name still says it is not installed. Tests.
- [ ] A folder that a running download is extracting into is never touched, whether that download runs in another
      process or in this one. Tests.
- [ ] A delete that could not remove every file is retried by the next delete in the same process. Its message says only
      what is true. Tests.
- [ ] `BMAC_DATA_DIR` ending in `/` or `/.` is treated as the same folder without it, so a linked data folder is refused
      either way. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The Tauri command (T-138) and UI (T-139). Partial downloads in `downloads/`. A sweep at app start.

## Context
- Found in T-137's review: a delete killed after its rename left 29,636 of 30,000 files in
  `versions/.extract-<name>-<pid>-<n>`. `remove_stale_extractions` in install/mod.rs removes such folders, but only when
  a later download extracts, and it skips the folders of its own process, so a long-running app never retries one.
- An extraction in this process and a leftover of this process have the same name pattern. Tell them apart by what is
  known, not by age.
- `launch::claim` does not exclude a download.
- Run `bmac` only as a debug build with `BMAC_DATA_DIR` set to a temp folder with made-up versions.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, then PASS again after a second commit that lets Cancel end a download's wait and gives a delete 30 seconds to get the versions folder. Not covered by a test: that a delete does wait before giving up; the reviewer saw it by hand.
