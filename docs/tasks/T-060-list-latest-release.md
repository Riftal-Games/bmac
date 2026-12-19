---
id: T-060
title: List 1.26.71.1 among the versions that run on this Mac
milestone: M1
area: backend
status: done
depends_on: [T-059]
e2e: false
paths:
  - crates/launcher-core/src/compat.rs
  - crates/launcher-core/src/launch/**
  - crates/launcher-cli/tests/versions_remote.rs
---

## Goal
A version with a launch recipe counts as running on this Mac. On a fresh machine, the version picker's Available
group then offers 1.26.71.1.

## Acceptance
- [ ] `compat::runs_on_this_mac` is true for every version that has a launch recipe, as well as for the current
      range. It is false for 1.26.0.2 and for other 1.26 releases without a recipe. Tests.
- [ ] `bmac versions remote` (mock versiondb in crates/launcher-cli/tests/versions_remote.rs) lists 1.26.71.1 as
      `in-range`. `--json` gives `runs_on_this_mac: true` for it.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Dropping 1.19.70 to 1.21.73 from the list. They have no recipe in M1, so their Play button stays off with a reason
  (T-065). Whether to drop them or give them a recipe is Nasir's question.
- UI changes: T-039's picker reads `runs_on_this_mac` already.

## Context
- ADR-010 decision 1, ADR-011 decision 1 and ADR-013 decision 6 held 1.26.71.1 back until a world loads. T-050 and
  T-053 load one on the pinned engine. Update the doc comment on `MACOS_ARM64` to say where the recipe versions come
  from.
- Read the recipe list from the launch module, so a version is offered only when bmac can start it.

## Log
- 2026-12-19 Nasir: versions without a launch recipe (1.19.70 to 1.21.73) are hidden from the version list, not
  shown greyed. Only versions that can play are listed.

## Result
Merged d9ff5aa (2026-12-19), full gate PASS (second run; the first failed on T-058's lock-wait test, unrelated;
T-061 fixes it). `runs_on_this_mac` is true for any version with a launch recipe (exact name) as well as the old
range; `bmac versions remote` lists 1.26.71.1. Hiding the old range is T-073, which also takes the stale doc
comments in versiondb/mod.rs:79 and the CLI help at main.rs:154.
