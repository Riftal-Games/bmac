---
id: T-003
title: Show only game versions that run on this Mac by default
milestone: M3a
area: backend
status: done
depends_on: [T-002]
e2e: false
paths:
  - crates/launcher-core/src/versiondb/**
  - crates/launcher-core/src/compat.rs
  - crates/launcher-core/src/lib.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
---

## Goal
`bmac versions remote` lists only release versions inside the range upstream supports on macOS arm64
(1.19.70 to 1.21.73), newest first. `--all` shows everything, with betas and out-of-range versions marked.

## Acceptance
- [x] `cargo test -p launcher-core compat::` passes, with tests for version-name ordering (`1.21.72.01` vs
      `1.21.80.3`, `1.20.70.06`), the two range bounds, a beta inside the range, and a name that does not parse
- [x] `cargo run -p launcher-cli -- versions remote | head -1` prints `1.21.72.01` (paste the output)
- [x] `cargo run -p launcher-cli -- versions remote --all | grep -c beta` is greater than 0, and those lines are
      marked as beta and outside the supported range where they are
- [x] `--json` output gains `"runs_on_this_mac": true|false`
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Any check of a downloaded folder (M1 registry). The 1.26.x MoltenVK path: it waits on S-1 / ADR-001.

## Context
- The range is from the upstream manifest README requirements table (docs/PLAN.md facts table;
  `docs/upstream/client-cli.md` "Docs that differ from source"). Keep the bounds in one constant with that citation,
  so ADR-001 can widen it later.
- In the arm64 list at `[vdb]` there is no 1.21.73 entry; the newest release at or below it is `1.21.72.01`
  (code 972107201). The list mixes name styles (`1.21.72.01`, `1.21.80.3`): compare numerically by part.
- Betas (`isBeta = 1`) need the account to be in the Play beta programme; hide them by default.
- Nasir chose an older game version for S-1 on 2026-12-17 (docs/STATUS.md).

## Log


- 2026-12-17 builder (backend-builder): `compat.rs` holds the macOS arm64 range 1.19.70 to 1.21.73 (ADR-001) and
  numeric version ordering. `bmac versions remote` shows in-range releases newest first (48 today); `--all` shows
  every version with a 4th column `in-range`/`out-of-range`; JSON gains `runs_on_this_mac` (true for in-range betas).
- 2026-12-17 reviewer: PASS. 21 of 22 mutations caught (the survivor changes nothing). One stale comment fixed.
- 2026-12-17 merged as 50c334d via task-finish (rebase, full gate PASS, squash, push).
