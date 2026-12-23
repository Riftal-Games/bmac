---
id: T-159
title: Warn that deleting a profile deletes its worlds
milestone: M2
area: ui
status: todo
depends_on: [T-158, T-136]
e2e: true
paths:
  - ui/src/ipc/profiles.ts
  - ui/src/ipc/profiles.test.ts
  - ui/src/library/**
  - e2e/specs/**
---

## Goal
Deleting a profile in the app says that its worlds go with it, and removes them.

## Acceptance
- [ ] The confirmation names what is lost: "Delete <name>?" with one line that says its worlds and packs are deleted
      too, with the number of worlds when it has any. Tests.
- [ ] Cancel and Escape delete nothing, and Delete is not the focused button when the confirmation opens. Tests.
- [ ] Delete asks the backend to remove the data. A failure shows one line and the profile stays in the list. Tests.
- [ ] `scripts/gate.sh fast` passes. E2E: deleting a profile with a made-up world removes that profile's folder, and a
      second profile's world stays.

## Out of scope
- An option to keep the worlds. Undo.

## Context
- Decided (Nasir, 2026-12-23): deleting a profile deletes its worlds too, with a clear warning first.
- ConfirmDelete.tsx and `deleteQuestion` in profileText.ts hold today's confirmation. The world list comes from
  ui/src/ipc/content.ts; if it cannot be read, the line stands without a number.
- After T-136 because both change the profile's options menu.

## Log
