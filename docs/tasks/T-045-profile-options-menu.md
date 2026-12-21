---
id: T-045
title: Rename or delete a profile from its options menu
milestone: M3b
area: ui
status: in_progress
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
