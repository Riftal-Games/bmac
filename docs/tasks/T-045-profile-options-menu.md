---
id: T-045
title: Rename or delete a profile from its options menu
milestone: M3b
area: ui
status: done
depends_on: [T-044]
e2e: false
paths:
  - ui/src/library/**
---

## Goal
The "Profile options" button next to the profile's name offers Rename and Delete.

## Acceptance
- [ ] "Profile options" opens a Radix DropdownMenu with Rename and Delete. Rename opens a small dialog with the name
      field (T-044's rules) and calls `profiles_rename(id, name)` once; focus returns to the options button. Tests.
- [ ] Delete asks in an AlertDialog ("Delete <name>?", Cancel and Delete, no other text) and calls
      `profiles_delete(id)` once; the first remaining profile is then selected and focused in the sidebar. Tests.
- [ ] With one profile left, Delete is off in the menu with the reason "Keep at least one profile". A failed call
      shows one line. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Deleting the profile's game version or any content: a profile owns no files yet. Duplicate (M2).

## Context
- Mockup A1-ProfileHome.html: the "…" button labelled "Profile options" sits right of the h1.
- `last_profile` from the backend is the same rule; the UI checks it first so the user never meets the error.

## Log
- 2026-12-21 Builder: ProfileOptions.tsx (Radix DropdownMenu, Rename sheet, Delete AlertDialog); T-044's sheet parts
  moved to Sheet.tsx and shared; Library's withCreated became withEdits (create, rename, delete drawn over the list
  until the next read). A failed delete shows one line in the header; unknown_profile counts as gone.
- 2026-12-21 Review FAIL: deleting the profile whose game runs left no Stop control. Fixed in e7227d2: Delete is off
  with "Stop the game first" (wording approved by the main session; not in the Acceptance) while that profile's game
  is not idle; edit reads the list on screen from a ref; rename unknown_profile closes and drops the profile.
- 2026-12-21 Re-review FAIL: the ref was synced in useEffect, so a delete answer right after a refetch commit could
  be drawn over the old list. Fixed in ac3a526 (useLayoutEffect), the exact one-line change the review asked for.
- 2026-12-21 Merged as c8dc7a1 (full gate PASS, 3 spec files). 427 UI tests.
