---
id: T-098
title: Send finished without path in the UI tests' download fixtures
milestone: M3b
area: ui
status: in_progress
depends_on: [T-043]
e2e: false
paths:
  - ui/src/**/*.test.ts
  - ui/src/**/*.test.tsx
---

## Goal
The UI tests send download events in the shape the backend sends since T-043: `{"event":"finished","apks_left":n}`.

## Acceptance
- [ ] The fixtures in versions/Download.test.tsx, library/MainAction.test.tsx and library/LaunchFiles.test.tsx send
      `finished` without `path`. ipc/versions.test.ts keeps one test that an extra field on the wire is dropped.
- [ ] `git grep -n '"path"' -- ui/src` finds no download-event fixture other than that one test.
- [ ] `scripts/gate.sh fast` passes.

## Log
