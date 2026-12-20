---
id: T-098
title: Send finished without path in the UI tests' download fixtures
milestone: M3b
area: ui
status: done
depends_on: [T-043]
e2e: false
paths:
  - ui/src/**/*.test.ts
  - ui/src/**/*.test.tsx
---

## Goal
The UI tests send download events in the shape the backend sends since T-043: `{"event":"finished","apks_left":n}`.

## Acceptance
- [x] The fixtures in versions/Download.test.tsx, library/MainAction.test.tsx and library/LaunchFiles.test.tsx send
      `finished` without `path`. ipc/versions.test.ts keeps one test that an extra field on the wire is dropped.
- [x] `git grep -n '"path"' -- ui/src` finds no download-event fixture other than that one test.
- [x] `scripts/gate.sh fast` passes.

## Log
- 2026-12-21 The Acceptance grep for `"path"` matched nothing before or after (fixtures write `path:`); checked with
  `git grep -n 'path:'`: only ipc/versions.test.ts:37 remains, the test that a stray field is dropped.

## Result
Merged 39189f5 (2026-12-21), full gate PASS. The UI tests send `finished` as the backend does.
