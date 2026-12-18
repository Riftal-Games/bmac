---
id: T-042
title: Show one overall download bar with the current file, keeping the file list behind Details
milestone: M3b
area: ui
status: todo
depends_on: [T-036, T-041]
e2e: true
paths:
  - ui/src/**
  - e2e/specs/google-download.e2e.ts
---

## Goal
While a version downloads, the profile header shows one bar for the whole version with the file being fetched now;
the per-file list sits behind a closed Details.

## Acceptance
- [ ] The wrapper parses `planned {files, total}`; `finished` no longer needs or exposes `path`. Tests, including a
      download with no `planned` event, which falls back to the sum of the known file totals.
- [ ] A2's card replaces the main action: "Downloading <version>", "<done> of <total>" (for example "120 MB of
      770 MB"), one `role="progressbar"` with `aria-valuenow` as a percent and that text as `aria-valuetext`, the
      current file as a short label ("Game" for base.apk, "Asset pack" for split_install_pack.apk, otherwise the name
      without `.apk`), and Cancel. Unpacking shows its own indeterminate bar. Tests.
- [ ] "Details" is a button with `aria-expanded`, closed by default; open, it shows the per-file rows. Test.
- [ ] Endings: a failure shows its title, one line and Retry; a cancel returns to Download; a finish shows Play. No
      path, Copy path, "Downloaded" panel or leftover-APK note remains: `downloadsFolder`, `copyPath` and the
      clipboard E2E test are deleted. Tests.
- [ ] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` pass.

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
