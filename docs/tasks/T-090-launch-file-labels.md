---
id: T-090
title: Show the launch files as one row in the download's progress
milestone: M3b
area: ui
status: done
depends_on: [T-088]
e2e: false
paths:
  - ui/src/versions/**
---

## Goal
While a recipe version downloads, the launch files (`playfab`, `graphics`, `mod`, `libmaesdk`) show as one row with a
plain label and their bytes added up, instead of four rows of internal ids.

## Acceptance
- [x] One function maps a progress event's `file` to what the panel shows: the four launch-file ids to one row
      labelled "Other files" (a placeholder until Nasir picks the word) whose done and total are their sums; APK names stay as they are
      today. Tests.
- [x] Download.tsx renders that row in the per-file list, with its progress bar's `aria-label` the same label. Test.
- [x] Unknown ids pass through as their own row, so a new source never disappears. Test.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- The overall bar and current-file label of T-042, which should take its label from the same function.

## Context
- Nasir's UI copy rule: say only what the player acts on. The player does nothing with these files, so they get one
  short row and no explanation.
- useDownload.ts keys rows by `file`; keep the raw ids in state so a later event finds its row.

## Log
- 2026-12-19 Nasir: agents may download the mvk-angle and PlayFab 1.9.5 zips from GitHub for this work; mod window only up to 1.26.71.1 (2607102); remove the vendored Google-Play-API and protobuf if only validation uses them; if the zip graphics files differ, switch to them after a world-load check. Launch-files row label stays "Other files" in profileText.ts (Nasir can change it).
- 2026-12-21 From T-088's review: ui/src/versions/downloadText.ts's `refused` ("Google Play refused … sign in again")
  and `check_failed` ("the one Google Play described") read wrong for a launch-file source; `not_checked_in` can no
  longer come from a download. Reword or remove when this file is touched, within the UI copy rule.
- 2026-12-21 Builder: `fileLabel` and `fileRows` in ui/src/versions/downloadText.ts; rows group by an internal key, so
  a file named "Other files" stays its own row; state keeps raw ids. The label lives in downloadText.ts, not
  profileText.ts (outside this task's paths). Review PASS: exact id matching is safe, since APK progress names are
  always `base.apk` or `split_{id}.apk`. The `refused`, `check_failed`, `network` and `timed_out` texts still name
  Google Play for launch-file failures; the words wait for Nasir. `not_checked_in` stays: `DownloadErrorKind` in
  ui/src/ipc/versions.ts still lists it. T-042 drops the rows and keeps `fileLabel` for its current-file label.

## Result
Merged 94e3057 (2026-12-21), full gate PASS (3 specs). The download panel shows a recipe version's launch files as one
"Other files" row (placeholder word) with summed bytes; unknown ids get their own row.
