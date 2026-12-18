---
id: T-038
title: List the profiles in the sidebar and show the selected one's header
milestone: M3b
area: ui
status: in_progress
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
- [ ] A "Profiles" group at the top of the sidebar lists `profiles_list` in order. Each item is a button with the
      name and a second line: the version; "<version> · Not downloaded" when it is not in `versions_installed`; "No
      version" when it is null. The selected one has `aria-current="page"`; the first profile is selected at start.
      "Get the game" stays below the list until T-041. Tests.
- [ ] The profile pane has an h1 with the name and the version as text (the picker comes in T-039); a version that is
      not installed adds "Not downloaded", and nothing else is said about state. Tests.
- [ ] Loading shows placeholders with an accessible name; a failed load shows one line ("Couldn't load profiles")
      with Retry; a profile name renders as text, never markup (test with an `<img onerror>` name).
- [ ] The E2E spec opens "Get the game" from the sidebar before its download steps;
      `BMAC_WDIO_PORT=4465 scripts/gate.sh full` passes.
- [ ] `scripts/gate.sh fast` passes.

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
