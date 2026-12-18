---
id: S-9
title: Find what makes the game call this Mac an unsupported device (ADR-009)
milestone: M0
area: core
status: done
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
- [x] `docs/upstream/device-support.md` names the check: the values the game reads for it (from the game library's
      strings or symbols and bmac-core's JNI shim, e.g. Android SDK level, device model, RAM, GL ES version), each
      with where it was found and the value bmac-core reports today.
- [x] An experiment in a scratch build changes the suspected value(s) and shows whether the notice goes away: the
      change (as a diff in the ADR, not committed to bmac-core), and the log or screenshot evidence for each run.
- [x] ADR-009 recommends a fix (a small bmac-core patch, a newer ANGLE with ES 3.1 on Metal, MoltenVK, or another
      route), with its cost and risks, and lists what testing a newer game version needs.
- [x] `git diff --stat main` lists only files in `paths`.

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
- 2026-12-18 core-builder: device tier = lowest of memory, SDK level and the GL_VERSION prefix; ANGLE Metal's
  `OpenGL ES 3.0` gives tier 6, and the server's mc-sunsetting_6 (or a missing tier) shows the notice. A string of
  `OpenGL ES 03.0.0` reached the main menu with no notice (prompt closed with X, not "Maybe later"). Faking ES 3.1
  crashed. Code diffs kept out of the repo (rule 3); experiment switches described in prose.
- 2026-12-18 merged as 24f7c7b via task-finish (full gate PASS).
- 2026-12-18 Nasir: priority is the latest releases, so ADR-009 option A (the 1.21 prefix patch) is not pursued;
  option C (real ES 3.1 via ANGLE on Vulkan over MoltenVK) continues as S-10.
