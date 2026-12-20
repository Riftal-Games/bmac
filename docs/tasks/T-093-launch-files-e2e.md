---
id: T-093
title: Drive the launch files' download and Play end to end against the mock
milestone: M3b
area: infra
status: done
depends_on: [T-089, T-090, T-091, T-092]
e2e: true
paths:
  - e2e/specs/**
  - e2e/wdio.conf.ts
---

## Goal
The E2E run shows, in the real app, that downloading the newest version also fetches its launch files, that a
missing launch file turns the header back to Download, and that Play turns on once they are in place.

## Acceptance
- [x] wdio.conf.ts passes `BMAC_STAND_IN_CHECKS_FILES=1` to the app (T-088 already passes the mock's launch sources
      and hashes).
- [x] google-download.e2e.ts: the download of the newest version shows the launch files' row, then Play is on.
      The data folder holds each launch file with the mock's hash, and the mock saw only ranged reads of the
      1.26.0.2 split.
- [x] With the PlayFab file deleted and the profile checked again, the header shows Download; pressing it fetches
      only the PlayFab archive (mock log), and Play turns on.
- [x] No request went to another host, `acceptTos` ran only on the explicit Accept, and play.e2e.ts still passes.
- [x] `BMAC_WDIO_PORT=4465 scripts/gate.sh full` passes.

## Out of scope
- The real archives, the real game and Google (covered by the live checks of T-080 to T-087).

## Context
- wdio starts the app again for each spec file against one data folder and one mock (T-068's notes), so the order
  of google-download and play matters.
- Radix opens menus and tooltips on pointer events; use the keyboard where a click does not (T-048).

## Log
- 2026-12-21 From T-092: write `/__mock/launch-sources` and `/__mock/launch-hashes` to files and point
  `BMAC_LAUNCH_SOURCES` and `BMAC_LAUNCH_HASHES` at them for the app; the example's download test shows the setup.
  From T-091: with `BMAC_STAND_IN_CHECKS_FILES=1` set globally, play.e2e.ts sees `files_missing` for a recipe version
  unless the launch files are fetched first. From T-088: check the graphics row and its files (the app tests cover
  libmaesdk, playfab and mod only).
- 2026-12-21 Main session: wdio's `BMAC_LAUNCH_SOURCES` and `BMAC_LAUNCH_HASHES` moved to T-088, whose download
  broke the E2E specs without them.
- 2026-12-21 From T-089: no spec reaches an installed version with a missing launch file (Download, then Play), a
  launch refused with files_missing, or the header without the "Not downloaded" badge. Cover them here.
- 2026-12-21 Builder: no per-file rows since T-042, so the launch files show as the card's "Other files" label. The
  refused Play with PlayFab deleted is both the "checked again" step and the files_missing case; the header shows no
  badge throughout. Review PASS; fixes: the re-download's labels must equal ["Other files"], and it starts from an
  enabled Download. Untested: files_wrong end to end; graphics, mod and libmaesdk fetched alone; the refusal reason
  by name. The card shows "split_config.arm64_v8a" raw for the native split.

## Result
Merged 85acb47 (2026-12-21), full gate PASS (google-download 19 passing). E2E downloads the newest version with all
7 launch files at the mock's hashes (1.26.0.2's split read only by ranges); deleting PlayFab refuses Play, offers
Download, and fetches only playfab.zip.
