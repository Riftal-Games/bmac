---
id: T-085
title: Keep the libmaesdk substitute in the launch-files folder instead of a version folder
milestone: M3b
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/launch/**
  - crates/launcher-cli/tests/launch.rs
  - docs/upstream/client-cli.md
  - docs/manual/M1-launch-files.md
  - src-tauri/src/game/tests.rs
---

## Goal
The 1.26.71.1 recipe takes 1.26.0.2's `libmaesdk.so` from `<data dir>/launch-files/substitutes/1.26.0.2/libmaesdk.so`,
so the launch needs no installed 1.26.0.2 and bmac never keeps a partial version folder.

## Acceptance
- [ ] The recipe's substitute lives under `launch-files/substitutes/<version>/<library>`, and the run folder's
      `lib/arm64-v8a/libmaesdk.so` links there. Role and refusal text are unchanged. Tests in launch:: updated,
      including a data folder with no `versions/1.26.0.2` whose check is `ready`.
- [ ] `bmac launch <id> --dry-run` and `--check` work with the new path; crates/launcher-cli/tests/launch.rs and its
      `BMAC_LAUNCH_HASHES` lines use it.
- [ ] client-cli.md (launch-files table and the run-folder note) and docs/manual/M1-launch-files.md (one step that
      copies `versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so` to the new path, and the sha256 check line) show the new
      path.
- [ ] Live, run by the main session: after that manual step on the real data folder, `bmac launch <id> --check`
      prints `ready`.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Fetching the library (T-086). Removing 1.26.0.2 from a developer's Mac.

## Context
- ADR-015 decision 4: only that library from 1.26.0.2, and no second version installed.
- Why it cannot stay in `versions/1.26.0.2/`: a folder there with only `lib/` is incomplete
  (`installed::is_complete`), so `install::make_room` deletes it when the player downloads 1.26.0.2, and removing an
  installed 1.26.0.2 would remove the substitute too.
- Keep the folder outside `mods/`: the client's mod loader reads `launch-files/mods`.
- It is a game file: data folder only, never in the repo (hard rule 1).

## Log
- 2026-12-19 Main session: paths widened to src-tauri/src/game/tests.rs (its fixture installs 1.26.0.2 for the substitute; test-only change). Main session copies the real libmaesdk.so to launch-files/substitutes/1.26.0.2/ (copy, not move).

## Result
Merged cd231cc (2026-12-19), full gate PASS. The 1.26.71.1 recipe takes 1.26.0.2's libmaesdk.so from
`launch-files/substitutes/1.26.0.2/libmaesdk.so` (`SUBSTITUTES_DIR`); an installed 1.26.0.2 no longer stands in.
The main session copied the real file there (hash 2f0c734b…, matches). Live: `bmac launch --check p2` printed
`ready`; `BMAC_SMOKE_PROFILE=p2 scripts/smoke-launch.sh` → "PASS smoke-launch: profile p2 rendered and stopped".
