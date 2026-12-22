---
id: T-117
title: Delete a world or pack from its row's menu after a confirmation
milestone: M5
area: ui
status: done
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
- [x] `contentDelete(profileId, kind, id): Promise<void>`, rejections as a `ContentErrorKind`. Tests.
- [x] Each row has a menu button labelled "More actions for <name>" with one item, Delete. Delete opens a confirmation
      in the style of the profile delete (ProfileOptions.tsx): "Delete <name>?", Cancel and a danger Delete. Escape and
      Cancel leave it, focus back on the menu button. Tests.
- [x] Confirming deletes, the row goes, the list reloads; focus moves to the next row's menu button, or the tab when the
      list is empty. Tests.
- [x] While the profile's game runs, Delete is off in the menu with "Stop the game to delete"; a `playing` failure
      shows that line too, `unknown_item` just reloads the list, anything else shows "Couldn't delete <name>". Tests.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Back up (the mockup's row button). Deleting several at once.

## Context
- Radix menus open on pointerdown; the E2E spec opens them with the keyboard (T-048 Context).

## Log
From T-115: a failed delete can also be `folder_unwritable` or `no_space`; both are "Couldn't delete". The E2E must delete a real item and check that one with the same id in another profile stays, since nothing else tests the command's argument order.
Builder (e2509d3; Sonnet 5.6): an open confirmation keeps the profile, kind, id and name of its row. It closes when that item is gone or its id has another name, and when another profile is shown; it stays for its own item when an import ends, the tab changes or the game starts. The profile delete's menu and confirmation moved into shared files. Gate fast PASS (674 UI tests). E2E: 4 of 5 specs passed, google-download failed on T-126's label. Not seen in the real app yet: the menu, the confirmation and a real delete.
Review (Opus 5.6): PASS. In the running app with test data, deleting one of two worlds with the same name removed only that one, and the same ids in a second profile stayed. 19 of 29 single code changes were caught by tests. Back to the builder: Delete is to be off while an import runs in the profile, because an updated pack comes in under the id an open confirmation holds; focus after a delete when an import added a row above; tests for the guards that had none. Left as it is: an import by another process, such as the `bmac` CLI, can still replace a pack while its confirmation is open.
Builder's changes (3807492): Delete is off while an import runs in the profile and during any reload of its lists; a failed reload closes the open confirmation; Import is off while a delete runs. Focus follows the list as it is at the delete. Guards without tests got them, except two that were removed (`chose` in RowMenu.tsx, `selectedProfileId` for the delete hook). Gate fast PASS (688 UI tests). Accepted by the main session: a new version of the same pack with the same name keeps the confirmation open, and Delete then removes that version. Back with the reviewer.
Second review (3807492; Opus 5.6): PASS. In the running app, with "Delete Rules?" open while an import replaced that pack, Delete was off and did nothing, the confirmation closed when the import ended, and the new pack stayed on disk. 20 of 25 single code changes were caught. Back to the builder: for about one frame after the reload, a press could still delete the replaced pack; and tests for the changes that were not caught. Known: a list or import that never answers keeps Delete off, and a screen reader hears that Delete is off but not why.
Last fix (9479bdb, rebased on main): the confirmation closes in a layout effect, before the next press can land, and Delete itself refuses unless the list still holds that item under its kind, id and name. Gate fast PASS (693 UI tests). The main session read the diff. The E2E test covers T-118's delete half too.
E2E (00cba11; Sonnet 5.6): PASS; the content spec passed 10 of 10 alone and 3 of 3 in the full suite. In the app, deleting one of two worlds with the same name, and then the pack, removed only those folders, and a second profile with the same ids kept everything. Cancel, Escape, the game running and an unwritable folder delete nothing. With the deleted world put back, or another item removed, the tests fail. "keeps Delete off while an import runs" failed once in 18 runs before its last fix: the test's release of the held import seems to have been lost before the app woke; not reproduced. It now retries only while the app still waits to open the list, so an import stuck later still fails it. The main session read the spec and looked at the screenshots. Not covered in the app: deleting an add-on, the dialog's buttons by keyboard, VoiceOver.
72a51ec Merged. Full gate PASS with the delete tests in it.
