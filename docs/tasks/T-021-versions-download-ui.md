---
id: T-021
title: Download a listed game version with progress
milestone: M3a
area: ui
status: todo
depends_on: [T-005, T-018, T-020]
e2e: false
paths:
  - ui/src/**
---

## Goal
Each version that runs on this Mac has a Download button. Pressing it streams progress per file through
`versions_download`, allows Cancel, offers Retry (which resumes) after a failure, and ends with the version
folder path and a Copy button.

## Acceptance
- [ ] `pnpm -C ui test --run` passes, with tests (mocked channel events) for progress, extracting, finished with
      path, cancelled, failed with each `kind`, and Retry calling `versions_download` again
- [ ] Download is disabled with a reason when signed out or when terms are required (tests)
- [ ] Only one download runs at a time; other buttons are disabled while it runs (test)
- [ ] Progress is announced to assistive tech (`role="progressbar"` with `aria-valuenow`) and respects reduced motion
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- Launching the downloaded version (M1). Revealing the folder in Finder (needs an opener plugin; later).

## Context
- Contract from T-018: `versions_download(name, on_event)`, `versions_download_cancel(name)`; events `started`,
  `progress { file, done, total }`, `extracting`, `finished { path }`, `failed { kind }`, `cancelled`.
- Screens from T-005 (list), T-019 (account), T-020 (terms).

## Log
