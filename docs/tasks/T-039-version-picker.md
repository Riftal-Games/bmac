---
id: T-039
title: Pick a profile's game version from Installed and Available groups
milestone: M3b
area: ui
status: done
depends_on: [T-038]
e2e: false
paths:
  - ui/src/App.test.tsx
  - e2e/specs/google-download.e2e.ts
  - ui/src/library/**
---

## Goal
The profile header's version picker sets the profile's game version, offering installed versions first and then
versions that can be downloaded.

## Acceptance
- [x] The picker is a Radix Select whose trigger is named "Version <name>", or reads "Choose a version" when the
      profile has none. Its list has a group labelled "Installed" (from `versions_installed`) and one labelled
      "Available" (`versions_remote` with `all` false, less the installed ones); an empty group is left out. Tests.
- [x] Choosing a version calls `profiles_set_version(id, version)` once; the header and the sidebar line show the new
      version. A failed call keeps the old version and shows one line saying what to do. Tests.
- [x] When the remote list cannot load, installed versions can still be chosen, and one line ("Couldn't load
      versions") with Retry shows under the header. Test.
- [x] Keyboard: Enter, Space or ArrowDown open the list, arrows move, Escape closes, focus returns to the trigger.
      One test; the rest is Radix's behaviour.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- The "Find a version" field in A1 (follow-up if the list grows long). Betas and versions that won't run on this
  Mac; the "Show all versions" switch stays on Get the game until T-041.
- Starting a download from the picker: choosing an available version only sets it; the main action (T-040) offers
  Download.

## Context
- Mockup A1-ProfileHome.html (picker open, 180 px trigger, 56 px high). In the mockup, Available options carry
  `aria-label="Download <v>"`; do not copy that, because choosing does not download.
- Reuse the remote list hook from ui/src/versions/useRemoteVersions.ts.
- New profile (T-044) reuses this picker for its Version field, so keep it a component that takes the value and an
  `onChange`.

## Log
- 2026-12-18 Nasir: the picker lists only releases that run on this Mac; no Show all option for betas or versions that won't run.
- 2026-12-18 ui-builder stopped: App.test.tsx:42 and google-download.e2e.ts:73 expect "No version" in the header, which this task changes to "Choose a version". Main session added both to paths (one line each; the e2e spec may also open the picker for a screenshot).
- 2026-12-18 ui-builder: VersionPicker (Radix Select, Installed then Available, releases that run on this Mac only),
  useChooseVersion (shows the choice at once, restores the old version with one line on failure), versionChoices;
  trigger widened to 180-240 px so "Choose a version" fits. Full gate passed after one covered-window stall.
- 2026-12-18 reviewer: PASS, no required fixes. Notes: no test for a second choice during a save (busy ref);
  the unknown_profile line can't show; a failure line survives leaving and returning to the profile; the frame and
  Get the game each request versions_remote.
- 2026-12-18 merged as 713a0a9 via task-finish (full gate with E2E PASS).
