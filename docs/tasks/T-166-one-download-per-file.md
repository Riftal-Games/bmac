---
id: T-166
title: Refuse a second download of the same version
milestone: M5
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/install/**
  - crates/launcher-core/src/download/**
  - crates/launcher-cli/**
  - crates/launcher-core/tests/install.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/**
---

## Goal
Two bmac processes never write to the same partly downloaded file.

## Acceptance
- [ ] While one process downloads a version, a second download of it in the same data folder, from the app or the CLI,
      ends at once with a clear error and leaves the first one's files alone. A test with two holders of the lock.
- [ ] The app shows the refusal as `busy` ("Busy right now"), not as a download that stopped unexpectedly. A test.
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
- Left for later: two processes that run `launch-files fetch`, or one of them next to a download, can still rename an
  archive the other unpacks, or share one temp file (launch_files/**). By reading, both end in a failed run that a
  retry fixes.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS. Of eight downloads started together, one ran and seven were refused in 15 ms with its files untouched; a killed download resumes. Accepted, all low: on a data folder that cannot be written, a second download of an installed version says permission denied instead of already installed; an emptied `downloads` folder is removed, which could fail a `launch-files fetch` started in the same instant once; a volume without `flock` cannot download, as other parts of bmac already need it. Not checked: the running app, a real download.
