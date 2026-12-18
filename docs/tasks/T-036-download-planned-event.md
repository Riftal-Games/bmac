---
id: T-036
title: Report a download's total size and file count once Google's plan is known
milestone: M3b
area: backend
status: done
depends_on: [T-033]
e2e: true
paths:
  - crates/launcher-core/src/install/**
  - crates/launcher-core/tests/install.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/versions_download.rs
  - src-tauri/src/download.rs
  - src-tauri/src/download/**
---

## Goal
As soon as Google's download plan is known, a download reports its total size and file count, so the UI can draw
one bar for the whole version.

## Acceptance
- [x] launcher-core's `install` sends `Event::Planned { files, total }` once, after the plan and before the first
      `File`; `total` is the sum of the plan's file sizes. Tests: sent with the right numbers; not sent when the plan
      fails.
- [x] `versions_download`'s channel gets `{"event":"planned","files":n,"total":n}` between `started` and the first
      `progress`; `every_download_event_serialises_to_its_event_tag_and_fields` covers it, still with no URL, cookie
      or token.
- [x] `bmac versions download` prints one line such as `12 files, 770.1 MB` before the progress lines (CLI test).
- [x] `scripts/gate.sh fast`, release clippy and release tests pass; `BMAC_WDIO_PORT=4475 scripts/gate.sh full`
      passes (the UI ignores the new event until T-042).

## Out of scope
- Drawing the overall bar (T-042). Removing `path` from `finished` (T-043).

## Context
- T-029 (closed) proposed `started {total, files}`. `started` is sent before the version lookup and Google's plan,
  and failures before the plan must still come after `started`, so the totals get their own event instead.
- The UI wrapper drops events it does not know (`toEvent` returns null in ui/src/ipc/versions.ts), so this merges
  safely before T-042 reads it.
- Resumed `.part` files: progress events report bytes on disk, resumed bytes included, so the UI's sum of `done`
  against `total` stays right.
- Depends on T-033 only because both edit the CLI's main.rs. Runs in parallel with T-035 and the UI tasks.

## Log
- 2026-12-18 backend-builder: core `Event::Planned { files, total }` once after the plan, before the first file;
  channel event `{"event":"planned","files","total"}`; the CLI prints "12 files, 770.1 MB" first. Nothing is sent
  when the plan fails.
- 2026-12-18 reviewer: PASS, no required fixes.
- 2026-12-18 merged as 574b168 via task-finish (full gate with E2E PASS).
