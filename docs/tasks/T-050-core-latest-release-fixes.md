---
id: T-050
title: Carry the engine fixes that let 1.26.71.1 load a world in bmac-core
milestone: M1
area: core
status: done
depends_on: [S-14]
e2e: false
paths:
  - (bmac-core repo) patches/**, its build or apply script, its README
  - core.lock
  - scripts/fetch-core.sh
  - docs/upstream/patches.md
  - docs/upstream/core-build.md
---

## Goal
A clean `scripts/fetch-core.sh` build of the pinned bmac-core carries every engine change that S-10 to S-14 needed
for 1.26.71.1, so that build (not a scratch one) loads a 1.26.71.1 world with the same game folder S-14 used.

## Acceptance
- [ ] bmac-core carries, one concern per patch or commit, and each row in docs/upstream/patches.md: the pin move
      (ADR-010 follow-up 2), the linker page-rounding fix (ADR-010 follow-up 1), `getTotalSpace`, the `webrtc::` hook
      names (including the `--webrtc-debug` lookups), the macOS condition-variable clock, and the
      `Java_com_xbox_httpclient_*` binding (ADR-013, ADR-014). No scratch logging or tracing code.
- [ ] `core.lock` points at the new bmac-core commit, and `scripts/fetch-core.sh` builds it from a clean cache
      (paste the tail).
- [ ] 1.21.72.01 still starts on that build and reaches its start screen (log lines pasted; main session clicks).
- [ ] 1.26.71.1 on that build, with S-14's game folder and mods, reaches its start screen; run left there for the
      main session to create a world (pid, run dir).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Shipping the mod, PlayFab, the borrowed `libmaesdk.so`, `mvk-angle` or FMOD through bmac (separate tasks; ADR-005
  questions stay open). Raising `compat.rs`. The other defects listed in ADR-013 and ADR-014.

## How to carry submodule changes
The changes sit in submodules of the manifest (mcpelauncher-client, mcpelauncher-core, libc-shim, and the linker's
bionic two levels down), which bmac-core does not fork. Keep them as patch files in bmac-core applied at build time
by bmac-core's own script, unless that proves unworkable; say so before creating any new repository. bmac's
`scripts/fetch-core.sh` may call that script but must not hold core source (hard rule 3).

## Context
- ADR-010 (follow-ups 1 and 2), ADR-013 and ADR-014, docs/upstream/libmaesdk-substitute.md and
  local-world-join.md. Scratch sources and diffs: S-10/src-up, S-13/scratch-*.diff, S-14/scratch-s14-main.diff
  (strip their logging). Launch setup: S-13/scripts/launch.sh, game folder S-11/game-c3, mods from S-13/runs/k1.

## Log
- 2026-12-19 S-14 reached a loaded 1.26.71.1 world on a scratch build; this task makes it reproducible.

## Result
Merged 4f0266e (2026-12-19), after one rerun of the full gate (an E2E stall from a covered window). bmac-core `ng`
fast-forwarded to 46e89d4, which carries the pin move, `bmac-prepare.sh` and six patches (linker rounding,
`getTotalSpace`, `webrtc::` hook names, the macOS condition-variable clock, the libHttpClient JNI binding).
`core.lock` points at it. On that build 1.21.72.01 and 1.26.71.1 each loaded a survival world (Deskward). Review
passed; its findings on the README's patch-editing advice, `RTLD_NOLOAD` for the binding and the patch-dir check
move to T-051.
