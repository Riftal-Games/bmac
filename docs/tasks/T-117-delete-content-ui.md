---
id: T-117
title: Delete a world or pack from its row's menu after a confirmation
milestone: M5
area: ui
status: in_progress
depends_on: [T-116, T-115]
e2e: true
paths:
  - ui/src/ipc/content.ts
  - ui/src/ipc/content.test.ts
  - ui/src/library/**
---

## Goal
Each world and pack row has a "More actions for <name>" menu whose Delete removes it once the player confirms.

## Acceptance
- [ ] `contentDelete(profileId, kind, id): Promise<void>`, rejections as a `ContentErrorKind`. Tests.
- [ ] Each row has a menu button labelled "More actions for <name>" with one item, Delete. Delete opens a confirmation
      in the style of the profile delete (ProfileOptions.tsx): "Delete <name>?", Cancel and a danger Delete. Escape and
      Cancel leave it, focus back on the menu button. Tests.
- [ ] Confirming deletes, the row goes, the list reloads; focus moves to the next row's menu button, or the tab when the
      list is empty. Tests.
- [ ] While the profile's game runs, Delete is off in the menu with "Stop the game to delete"; a `playing` failure
      shows that line too, `unknown_item` just reloads the list, anything else shows "Couldn't delete <name>". Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Back up (the mockup's row button). Deleting several at once.

## Context
- Radix menus open on pointerdown; the E2E spec opens them with the keyboard (T-048 Context).

## Log
From T-115: a failed delete can also be `folder_unwritable` or `no_space`; both are "Couldn't delete". The E2E must delete a real item and check that one with the same id in another profile stays, since nothing else tests the command's argument order.
