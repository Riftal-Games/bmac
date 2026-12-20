---
id: T-090
title: Show the launch files as one row in the download's progress
milestone: M3b
area: ui
status: in_progress
depends_on: [T-088]
e2e: false
paths:
  - ui/src/versions/**
---

## Goal
While a recipe version downloads, the launch files (`playfab`, `graphics`, `mod`, `libmaesdk`) show as one row with a
plain label and their bytes added up, instead of four rows of internal ids.

## Acceptance
- [ ] One function maps a progress event's `file` to what the panel shows: the four launch-file ids to one row
      labelled "Other files" (a placeholder until Nasir picks the word) whose done and total are their sums; APK names stay as they are
      today. Tests.
- [ ] Download.tsx renders that row in the per-file list, with its progress bar's `aria-label` the same label. Test.
- [ ] Unknown ids pass through as their own row, so a new source never disappears. Test.
- [ ] `scripts/gate.sh fast` passes.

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
