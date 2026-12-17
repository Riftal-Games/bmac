---
id: T-021
title: Download a listed game version with progress
milestone: M3a
area: ui
status: done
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
- [x] `pnpm -C ui test --run` passes, with tests (mocked channel events) for progress, extracting, finished with
      path, cancelled, failed with each `kind`, and Retry calling `versions_download` again
- [x] Download is disabled with a reason when signed out or when terms are required (tests)
- [x] Only one download runs at a time; other buttons are disabled while it runs (test)
- [x] Progress is announced to assistive tech (`role="progressbar"` with `aria-valuenow`) and respects reduced motion
- [x] `scripts/gate.sh fast` passes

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
- 2026-12-17 ui-builder: Download button per runnable version, per-file progress bars, Cancel, Retry, finished path
  with Copy, a plain message for every error kind, `apks_left` note. Download enabled only when signed in and
  `terms.ready`. T-005 items: developer screens lazy behind a build-time flag, no row delays under reduced motion,
  tokens.
- 2026-12-17 reviewer: PASS. Fixes: "part kept" only on cancel (extraction failures delete the downloads folder); a
  run that returns with no last event ends `internal` after 2 s; leaving the screen cancels the download;
  terms_not_accepted / terms_changed re-read the terms (never accept) so the terms screen reopens; clipboard write
  inside the click; `__BMAC_DEV__` Vite define replaces `isDevMode` (paths widened to vite.config.ts and
  vite-env.d.ts; release build has no GetTheGame chunk); `already_installed` is a neutral note.
- Not checked in the real window yet: Copy path through `navigator.clipboard` in WKWebView (T-022).
- Size: about 1,350 lines (about 480 tests, about 110 message text) against the 400-line rule.
- 2026-12-17 merged as b080a2b via task-finish (rebase, full gate with E2E PASS, squash, push).
