---
id: T-042
title: Show one overall download bar with the current file, and no per-file list
milestone: M3b
area: ui
status: done
depends_on: [T-036, T-041]
e2e: true
paths:
  - ui/src/**
  - e2e/specs/google-download.e2e.ts
---

## Goal
While a version downloads, the profile header shows one bar for the whole version with the file being fetched now;
there is no per-file list.

## Acceptance
- [x] The wrapper parses `planned {files, total}`; `finished` no longer needs or exposes `path`. Tests, including a
      download with no `planned` event, which falls back to the sum of the known file totals.
- [x] A2's card replaces the main action: "Downloading <version>", "<done> of <total>" (for example "120 MB of
      770 MB"), one `role="progressbar"` with `aria-valuenow` as a percent and that text as `aria-valuetext`, the
      current file as a short label ("Game" for base.apk, "Asset pack" for split_install_pack.apk, otherwise the name
      without `.apk`; a launch file uses T-090's `fileLabel`), and Cancel. Unpacking shows its own indeterminate bar. Tests.
- [x] No per-file rows anywhere, open or behind a toggle. Unused row code (T-090's `fileRows`) is removed. Test.
- [x] Endings: a failure shows its one line and Retry (its title is announced, not shown); a cancel returns to Download; a finish shows Play. No
      path, Copy path, "Downloaded" panel or leftover-APK note remains (the clipboard E2E test went with T-041).
      Tests.
- [x] After Cancel, a finish or a failure, focus goes to the main action (`[data-main-action]`), not the page body.
      Tests.
- [x] Dead download code is removed: `downloadFailures` bodies (only titles are read), `copyPath`, `copied`,
      `CopyResult`, "Path copied.", `downloadsFolder`, `apksLeft`. The announcer titles for every failure kind,
      not_checked_in, disk and unusable included, are tested.
- [x] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` pass.

## Out of scope
- Removing `path` from the backend event (T-043, after this). Download speed or time left.

## Context
- Replaces T-029 (closed). Nasir asked for this at T-023 after a real download showed 12 per-file bars (base, 10
  small splits, a 677 MB `split_install_pack.apk`).
- Contract: T-036's `planned` event comes between `started` and the first `progress`. One live region announces a
  start, an end or a cancel, never a progress tick (downloadText.ts's rule).
- Mockup A2-Download.html: the card sits under the header, the version picker and main action are hidden while it
  runs, and the sidebar line reads "<version> · Downloading".
- `apks_left` is no longer shown: without a folder path the user cannot act on it. Logged as a follow-up for
  launcher-core (clean up leftover APKs itself).

## Log
- 2026-12-21 Nasir, on a real 1.26.71.1 download (13 per-file bars): "bad ux, looks spammy"; wants one bar over the
  measured total, with the name changing as files change. The Details list is dropped: nothing in it is actionable.
  Runs after T-089 and T-090 (both touch ui/src/versions or ui/src/library) and T-041.
- 2026-12-21 From T-041's review: focus after Cancel and the dead download code, added to Acceptance.
- 2026-12-21 Review PASS with fixes. Failure ending: the line and Retry, with the title only announced; shown, it
  repeated the line (copy rule). Acceptance reworded. Without a `planned` event the bar is indeterminate with the byte
  text, because holding it pinned the bar at 100% after base.apk.
- 2026-12-21 Fixes: the bar holds only once a plan is known; focus checks after a finish and on unpacking; the E2E
  no-.apk check can't pass empty. Untested: no E2E view of the measured bar (the mock finishes too fast); cancel and
  failure only in UI tests; reduced motion not checked in a real window.

## Result
Merged 4d61150 (2026-12-21), full gate PASS (3 specs). While a version downloads the header shows one card:
"Downloading <version>", "<done> of <total>", one bar, the current file's short name and Cancel; no per-file list.
