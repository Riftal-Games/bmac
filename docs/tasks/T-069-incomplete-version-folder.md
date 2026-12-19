---
id: T-069
title: Treat an incomplete version folder as not installed, and let Download replace it
milestone: M3b
area: backend
status: in_progress
depends_on: [T-040]
e2e: false
paths:
  - crates/launcher-core/src/versions/**
  - crates/launcher-core/src/google/download/**
---

## Goal
A version folder left half-written (a stopped or failed download, a deleted file) never blocks the player:
`versions_installed` does not list it, and downloading that version again replaces or resumes it instead of
failing with `already_installed`.

## Acceptance
- [ ] `versions_installed` lists a version only when its folder passes the same completeness check the download
      writes at the end (test with a folder missing its marker or a split).
- [ ] Downloading a version whose folder is incomplete resumes or replaces it and ends `finished` (test).
- [ ] `already_installed` is returned only for a complete folder (test).
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-040 review: the header shows "This version can't be used. Choose another version." as a stopgap for
  `already_installed` on a folder the installed list does not show; this task lets that line go (follow-up in the
  UI after merge). T-021 and T-031 logs.

## Log
