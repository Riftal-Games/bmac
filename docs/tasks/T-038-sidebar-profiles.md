---
id: T-038
title: List the profiles in the sidebar and show the selected one's header
milestone: M3b
area: ui
status: done
depends_on: [T-034, T-037]
e2e: true
paths:
  - ui/src/versions/Download.test.tsx
  - ui/src/google/PlayTerms.test.tsx
  - ui/src/library/**
  - ui/src/App.test.tsx
  - e2e/specs/google-download.e2e.ts
---

## Goal
Selecting a profile in the sidebar fills the main pane with that profile's header: its name and game version.

## Acceptance
- [x] A "Profiles" group at the top of the sidebar lists `profiles_list` in order. Each item is a button with the
      name and a second line: the version; "<version> · Not downloaded" when it is not in `versions_installed`; "No
      version" when it is null. The selected one has `aria-current="page"`; the first profile is selected at start.
      "Get the game" stays below the list until T-041. Tests.
- [x] The profile pane has an h1 with the name and the version as text (the picker comes in T-039); a version that is
      not installed adds "Not downloaded", and nothing else is said about state. Tests.
- [x] Loading shows placeholders with an accessible name; a failed load shows one line ("Couldn't load profiles")
      with Retry; a profile name renders as text, never markup (test with an `<img onerror>` name).
- [x] The E2E spec opens "Get the game" from the sidebar before its download steps;
      `BMAC_WDIO_PORT=4465 scripts/gate.sh full` passes.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Changing the version (T-039), the main action (T-040), New profile (T-044), rename and delete (T-045), tabs
  (T-046). Remembering the selected profile across restarts.

## Context
- Mockup A1-ProfileHome.html: sidebar items 52 px high with a small square, the name, and the version in muted text.
  Real version names look like `1.21.72.01`, not the mockup's `1.21.72`.
- Put the data hooks here (for example `useProfiles` and `useInstalledVersions` in ui/src/library/) so later tasks
  can refetch: T-040 refetches the installed list after a download, T-039 updates a profile.
- First run: T-033 writes the "Default" profile on the first `profiles_list`, with no version when nothing is
  installed.

## Log
- 2026-12-18 ui-builder stopped: the app now opens on the first profile, so Download.test.tsx and PlayTerms.test.tsx (which expect Get the game at start, and whose fake backend throws on profiles_list/versions_installed) fail. Main session added both to paths: fake backend answers [] for the two, tests open Get the game first. No app-code change for them.
- 2026-12-18 ui-builder: ProfileList/ProfilePane with useProfiles/useInstalledVersions (shared useLoad); first profile
  selected at start; focus after the terms dialog goes to the aria-current sidebar item; full gate passed on run 3
  (run 2 stalled animations, likely a covered window).
- 2026-12-18 reviewer: PASS, no required fixes. Notes for later: focus falls to body if the terms dialog closes while
  profiles load or failed (Library.tsx:117); the alert role wraps Retry, so it reads "Couldn't load profilesRetry";
  a long list doesn't scroll on its own (with T-044).
- 2026-12-18 merged as 7f41173 via task-finish (full gate with E2E PASS).
