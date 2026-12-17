---
id: T-021
title: Download a listed game version with progress
milestone: M3a
area: ui
status: in_progress
depends_on: [T-005, T-018, T-020]
e2e: false
paths:
  - ui/src/**
  - ui/vite.config.ts
  - ui/src/vite-env.d.ts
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
- From T-005's review: `isDevMode()`'s default parameter keeps the developer screens in release bundles (unreachable).
  Make the screens a `lazy` import behind the flag, or test the env flags directly at the call site, so release
  bundles drop them. Also: skip per-row delays under reduced motion; move the hard-coded sizes and the danger glow
  in GetTheGame.tsx into tokens.
- Contract as merged (read src-tauri/src/download.rs and ipc.rs for the exact JSON): `versions_download(name,
  onEvent: Channel)` returns null after the last event, or fails at once with `busy`; events `started`,
  `progress {file, done, total}` (first per file has done 0), `extracting`, then exactly one of
  `finished {path, apks_left}`, `failed {kind}`, `cancelled`. `versions_download_cancel(name) -> bool`. A cancel
  during setup takes effect when the first file starts; during extraction the download still ends `finished`.
  Error kinds are fixed snake_case strings (see ipc.rs `ErrorKind`); unknown ones become `unknown`.
- `apks_left > 0` on finished: tell the user some downloaded APK files could not be deleted from
  `<data>/downloads/<name>` and can be removed by hand.
- Terms (T-020): use `useGoogleTerms`'s `ready` to enable Download and `termsRequired` for the reason; both hooks are
  owned by GetTheGame. `versions_remote` now fails with an error kind string.
- Screens from T-005 (list), T-019 (account), T-020 (terms).

## Log
