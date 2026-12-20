---
id: T-088
title: Send launch-file progress through the app's download command
milestone: M3b
area: backend
status: done
depends_on: [T-087]
e2e: false
paths:
  - src-tauri/src/download.rs
  - src-tauri/src/download/tests.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/tests.rs
  - e2e/wdio.conf.ts
---

## Goal
`versions_download` runs T-087's download, so the app's download of 1.26.71.1 also brings its launch files, and an
installed version with missing launch files can be completed from the app.

## Acceptance
- [x] The channel's `planned` total includes the launch files, and each launch file sends `progress` events with its
      source id as `file`. Tests in src-tauri/src/download/tests.rs against mockito with the memory store.
- [x] For an installed recipe version with a launch file missing, `versions_download` ends `finished`, not
      `failed` `already_installed`. Test.
- [x] Launch-file errors map onto the existing `ErrorKind`s (a hash or size mismatch is `check_failed`, a refused
      host is `refused`, terms are `terms_not_accepted`), so the UI's wrapper needs no new kind. Tests in
      src-tauri/src/tests.rs.
- [x] wdio.conf.ts writes the mock's `/__mock/launch-sources` and `/__mock/launch-hashes` to temp files and passes
      `BMAC_LAUNCH_SOURCES` and `BMAC_LAUNCH_HASHES` to the app, so the E2E download of the newest version fetches its
      launch files from the mock. No spec changes.
- [x] `scripts/gate.sh fast` passes, and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` passes.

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
- 2026-12-21 Main session: the first merge's full gate failed: google-download.e2e.ts and play.e2e.ts got "Download
  failed" because the app now fetches 1.26.71.1's launch files from the real hosts, which the E2E proxy refuses.
  T-093's first Acceptance item (without `BMAC_STAND_IN_CHECKS_FILES`) moves here; paths widened to wdio.conf.ts.
- 2026-12-21 Builder: `versions_download` runs `install::make_ready`; launch-file errors map onto existing kinds;
  every "sign in again" failure (not signed in, `NoEmail`, `NotCheckedIn`, `BadAuthentication`) is `not_signed_in`
  in both `ReadyError` shapes. Download changes: `NotCheckedIn` was `not_checked_in`, `BadAuthentication` was
  `refused`, an APK `HostNotAllowed` was `internal` (unreachable). Review PASS; fixes: the download tests drop
  intermediate progress (checked to count up for the file in progress), `InvalidRange` named.
- Merge attempts 1 to 3 failed the full gate: first the E2E proxy refused the real launch-file hosts (wdio fixed, see
  above), then twice the first four google-download tests (sidebar not clickable, combobox and "Get the game"
  missing) while the download itself passed. The builder reproduced it 2 times in 5 between 02:07 and 02:14 only,
  then 16 E2E runs and 2 full gates passed; screenshots showed a stalled animation. Not explained; one guess is the
  test window being covered by another full-screen window, which stops WebKit's frames. No fix committed.

## Result
Merged 8e7419e (2026-12-21), full gate PASS (3 specs). The app's download of a recipe version brings its launch
files, with `planned` including them and `progress` per source id; an installed version with a missing launch file
finishes with only that file. E2E's app gets the mock's launch sources and hashes.
