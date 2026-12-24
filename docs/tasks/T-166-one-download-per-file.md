---
id: T-166
title: Refuse a second download of the same version
milestone: M5
area: backend
status: in_progress
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/install/**
  - crates/launcher-core/src/download/**
  - crates/launcher-cli/**
---

## Goal
Two bmac processes never write to the same partly downloaded file.

## Acceptance
- [ ] While one process downloads a version, a second download of it in the same data folder, from the app or the CLI,
      ends at once with a clear error and leaves the first one's files alone. A test with two holders of the lock.
- [ ] A killed download leaves nothing that blocks the next one, which resumes as today. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Sharing one download between two processes. Downloads of different versions side by side.

## Context
- Found on 2026-12-24: Nasir ran `bmac versions download` twice for the same version and folder. Both runs append to one
  `.part` (download/mod.rs), so the finished file would fail its hash check and be deleted: nothing wrong is installed,
  but the whole download is lost. The second run also renames the first one's finished APKs back to `.part`
  (install/mod.rs, `fetch_all`).
- An exclusive `flock`, as install/leftovers.rs and launch/running.rs use, ends with its process.
- In a terminal the CLI prints a line per progress tick, hundreds with the same percentage. Print one per whole percent.

## Log
