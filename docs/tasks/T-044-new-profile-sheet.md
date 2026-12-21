---
id: T-044
title: Create a profile from the New profile sheet
milestone: M3b
area: ui
status: in_progress
depends_on: [T-042]
e2e: false
paths:
  - ui/src/library/**
---

## Goal
"New profile" in the sidebar opens a sheet that creates a profile from a name and a game version.

## Acceptance
- [ ] "New profile" under the profile list opens a Radix Dialog titled "New profile" with a Name field (placeholder
      "Profile name") and T-039's picker as Version, set to the newest installed version, else the newest available
      one. Focus starts in Name; Cancel and Escape close it without a call. Tests.
- [ ] Create calls `profiles_create(name, version)` once and selects the new profile. The button reads "Create and
      download" when the version is not installed and a download can start, and then also starts it; otherwise it
      reads "Create". Tests.
- [ ] An empty or over-long name keeps Create off, with the reason under the field ("Enter a name", "Use 40
      characters or fewer"); a failed call keeps the sheet open with one line. Under the picker, "Not downloaded"
      shows for a version that is not installed. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The version's download size under the picker (A4 shows one): it is known only once Google's plan is asked for.
- Copying another profile's settings.

## Context
- Mockup A4-NewProfile.html (440 px sheet, 48 px fields, Cancel and the primary button at the bottom right).
- Name rules come from T-033: trimmed, 1 to 40 characters, no control characters; duplicates allowed.
- Whether a download can start is the same rule T-040 uses for the header's Download.

## Log
