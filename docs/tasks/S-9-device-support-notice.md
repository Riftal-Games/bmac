---
id: S-9
title: Find what makes the game call this Mac an unsupported device (ADR-009)
milestone: M0
area: core
status: in_progress
depends_on: [S-8]
e2e: false
paths:
  - docs/decisions/ADR-009-device-support-notice.md
  - docs/upstream/device-support.md
---

## Goal
Know which value makes 1.21.72.01 show "This device is no longer supported" under bmac-core, and what it would take
to clear it, so newer versions keep running. No product code: experiments in a scratch clone outside the repo.

## Acceptance
- [ ] `docs/upstream/device-support.md` names the check: the values the game reads for it (from the game library's
      strings or symbols and bmac-core's JNI shim, e.g. Android SDK level, device model, RAM, GL ES version), each
      with where it was found and the value bmac-core reports today.
- [ ] An experiment in a scratch build changes the suspected value(s) and shows whether the notice goes away: the
      change (as a diff in the ADR, not committed to bmac-core), and the log or screenshot evidence for each run.
- [ ] ADR-009 recommends a fix (a small bmac-core patch, a newer ANGLE with ES 3.1 on Metal, MoltenVK, or another
      route), with its cost and risks, and lists what testing a newer game version needs.
- [ ] `git diff --stat main` lists only files in `paths`.

## Out of scope
- Committing patches to bmac-core, packaging ANGLE or MoltenVK, Rust or UI code.
- Downloading other game versions (needs Nasir signed in; list it as a follow-up step instead).

## Context
- S-8 (ADR-001): 1.21.72.01 runs; ANGLE Metal reports `OpenGL ES 3.0.0 (ANGLE 2.1.24882 git hash: c7068f790980)`.
  The notice says support ended in March 2025 and this is the final update for the device; worlds still play.
- Scratch build and launch from S-8: the client binary, the copied ANGLE libraries and the launch command are in
  ADR-001 and `docs/upstream/core-build.md`. `nohup` strips `DYLD_LIBRARY_PATH` (SIP), so start the client directly.
- Use scratch data folders (`-dd`, `-dc`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`) so neither bmac's nor upstream's
  data folder changes. Never copy or commit game files. Reading strings or symbols from the game library on disk
  for this check is fine; don't publish game text beyond short identifiers.
- Screenshots: the main session holds the Deskward session; ask it for a screenshot when needed.

## Log
- 2026-12-18 Nasir: start the spike.
