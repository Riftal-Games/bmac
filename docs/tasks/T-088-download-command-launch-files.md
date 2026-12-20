---
id: T-088
title: Send launch-file progress through the app's download command
milestone: M3b
area: backend
status: in_progress
depends_on: [T-087]
e2e: false
paths:
  - src-tauri/src/download.rs
  - src-tauri/src/download/tests.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/tests.rs
---

## Goal
`versions_download` runs T-087's download, so the app's download of 1.26.71.1 also brings its launch files, and an
installed version with missing launch files can be completed from the app.

## Acceptance
- [ ] The channel's `planned` total includes the launch files, and each launch file sends `progress` events with its
      source id as `file`. Tests in src-tauri/src/download/tests.rs against mockito with the memory store.
- [ ] For an installed recipe version with a launch file missing, `versions_download` ends `finished`, not
      `failed` `already_installed`. Test.
- [ ] Launch-file errors map onto the existing `ErrorKind`s (a hash or size mismatch is `check_failed`, a refused
      host is `refused`, terms are `terms_not_accepted`), so the UI's wrapper needs no new kind. Tests in
      src-tauri/src/tests.rs.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Any UI change (T-089, T-090). Removing `path` from `finished` (T-043).

## Context
- src-tauri holds thin wrappers only; the logic is T-087's.
- The UI redraws on every progress event; launch-file progress goes through the same throttle as the APKs'
  (`install::PROGRESS_INTERVAL`).

## Log
- 2026-12-21 From T-087's review: `ReadyError::Version` means the version step or the account refused, `LaunchFiles`
  means the version is on disk; read the variant docs in install/ready.rs. Decide whether other "sign in again"
  failures (`ServiceToken(Refused(BadAuthentication))`, `NoEmail`, `NotCheckedIn`) should share the not-signed-in
  shape for the UI. `InstallError::LinkedFolder { folder: "substitutes" }` still says "game versions" in its message.
  A cancel during the launch files keeps the version and the next download resumes; the app's cancel should be
  tested end to end here.
