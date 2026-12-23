---
id: T-159
title: Warn that deleting a profile deletes its worlds
milestone: M2
area: ui
status: done
depends_on: [T-158, T-136, T-161]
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
- [ ] Delete asks the backend to remove the data. After every answer, failures included, the profile list is read again.
      A refusal shows one line and the profile stays. When the profile is gone but some of its files are not, the line
      does not say that the profile is still there. Tests.
- [ ] `scripts/gate.sh fast` passes. E2E: deleting a profile with a made-up world removes that profile's folder, and a
      second profile's world stays.

## Out of scope
- An option to keep the worlds. Undo.

## Context
- Decided (Nasir, 2026-12-23): deleting a profile deletes its worlds too, with a clear warning first.
- ConfirmDelete.tsx and `deleteQuestion` in profileText.ts hold today's confirmation. The world list comes from
  ui/src/ipc/content.ts; if it cannot be read, the line stands without a number.
- After T-136 because both change the profile's options menu.
- `profiles_delete` (T-158) takes an optional `withData`; only `true` removes the data. `folder_unwritable` means that
  the profile is still listed with all its data. `disk` can mean that the profile is gone and some files are left, which
  the next delete with data removes.
- A delete with data waits while a profile is duplicated or a version is deleted, and holds off a launch meanwhile.
  T-139's useDeleteVersion.ts shows how a running delete is held by the frame, and how a failure line is cleared.
- The frame passes the installed versions, the running duplicate and the running delete around already; keep one place
  that says what is running.

## Log

Build (Sonnet 5.6), review (Opus 5.6): PASS twice; E2E: PASS, four full runs in a row on the committed code. A confirmed delete removed the profile's three folders and left everything else byte for byte. After a delete the focus is on the selected profile's sidebar row, as T-045 says. Not covered in the real app: files left behind, a full disk, an unreadable world list, a double click. Known: if the profile is gone with files left and the list cannot be read either, no line says so after Retry; a world added from outside bmac while the dialog is open leaves the number old.
