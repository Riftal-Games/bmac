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
Builder (e2509d3; Sonnet 5.6): an open confirmation keeps the profile, kind, id and name of its row. It closes when that item is gone or its id has another name, and when another profile is shown; it stays for its own item when an import ends, the tab changes or the game starts. The profile delete's menu and confirmation moved into shared files. Gate fast PASS (674 UI tests). E2E: 4 of 5 specs passed, google-download failed on T-126's label. Not seen in the real app yet: the menu, the confirmation and a real delete.
Review (Opus 5.6): PASS. In the running app with test data, deleting one of two worlds with the same name removed only that one, and the same ids in a second profile stayed. 19 of 29 single code changes were caught by tests. Back to the builder: Delete is to be off while an import runs in the profile, because an updated pack comes in under the id an open confirmation holds; focus after a delete when an import added a row above; tests for the guards that had none. Left as it is: an import by another process, such as the `bmac` CLI, can still replace a pack while its confirmation is open.
