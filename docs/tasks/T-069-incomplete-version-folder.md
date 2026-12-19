---
id: T-069
title: Treat an incomplete version folder as not installed, and let Download replace it
milestone: M3b
area: backend
status: done
depends_on: [T-040]
e2e: false
paths:
  - crates/launcher-core/src/install/**
  - crates/launcher-core/src/installed/**
  - crates/launcher-core/src/apk/extract/**
  - crates/launcher-core/tests/install.rs
  - crates/launcher-cli/tests/versions_download.rs
---

## Goal
A version folder left half-written (a stopped or failed download, a deleted file) never blocks the player:
`versions_installed` does not list it, and downloading that version again replaces or resumes it instead of
failing with `already_installed`.

## Acceptance
- [ ] One completeness rule (manifest plus `lib/arm64-v8a/libminecraftpe.so`, as `installed` uses today) is shared by
      `installed` and `install` (test).
- [ ] Downloading a version whose folder is incomplete moves it aside to a dot-named folder, deletes it, extracts
      fresh and ends `finished`; extraction no longer refuses that case (test).
- [ ] `already_installed` is returned only for a complete folder (test).
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-040 review: the header shows "This version can't be used. Choose another version." as a stopgap for
  `already_installed` on a folder the installed list does not show; this task lets that line go (follow-up in the
  UI after merge). T-021 and T-031 logs.

## Log
- 2026-12-19 Rescoped (builder found the paths wrong; no completeness marker exists). Option A: no marker, so a
  folder missing only a split still counts as installed. Deleting an incomplete folder needs no prompt: it holds
  only partial game files. A marker is left for later.

## Result
Merged c73292f (2026-12-19), full gate PASS. `installed::is_complete` is the one rule; `install::make_room` refuses
a complete or linked folder and moves anything else aside and deletes it before asking Google; a folder completed
in the gap is put back as `already_installed`. Follow-up T-070: drop the UI stopgap line; a linked folder now maps
to `disk`, whose header line ("Not enough space") is wrong for it.
