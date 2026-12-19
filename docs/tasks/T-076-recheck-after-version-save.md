---
id: T-076
title: Check the game again once a chosen version is saved
milestone: M1
area: ui
status: done
depends_on: [T-065]
e2e: false
paths:
  - ui/src/library/**
  - ui/src/game/**
---

## Goal
Found by T-068: picking a version in the header shows it at once (`useChooseVersion`), which changes the check key in
Library.tsx (`checkKey`, line 134) and runs `gameCheck` while the profile save is still in flight. When the check
reads the profile first it answers `no_version`, Play shows greyed "Playing isn't available yet", and nothing
checks again after the save lands. Only a reload clears it.

## Acceptance
- [ ] After a version choice is saved, the game check runs (again) and its answer is the one shown; an answer from a
      check that started before the save landed is never the last one shown.
- [ ] A test reproduces the race first (check answers `no_version` while the save is pending, `ready` after) and
      fails on main, then passes.
- [ ] A failed save does not leave a stale `ready`.
- [ ] `scripts/gate.sh fast` passes.

## Context
- T-065 Result; T-068 Log (the e2e run that found it).

## Log

## Result
Merged (2026-12-19), full gate PASS. The game check's key in Library.tsx also records whether the shown profile's
version is being saved, so the end of the save cancels any check in flight and checks the stored profile again.
Tests: the race (no_version while saving, ready after), a late stale answer ignored, and a failed save.
