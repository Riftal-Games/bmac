---
id: T-148
title: Import a game version folder from Settings
milestone: M3b
area: ui
status: done
depends_on: [T-147, T-139]
e2e: true
paths:
  - ui/src/ipc/versions.ts
  - ui/src/ipc/versions.test.ts
  - ui/src/library/**
---

## Goal
Settings has an Import button beside "Game versions" that adds a version folder the player picks.

## Acceptance
- [ ] `versionsImport(): Promise<string | null>`, rejections as a typed kind. Tests.
- [ ] The section now shows with no version installed, with Import and no list. While a call runs the button is busy
      and a second press does nothing; Cancel in the panel changes nothing. Tests.
- [ ] After an import the version is in the list, and in the version picker's Installed group without a restart.
      Tests.
- [ ] Each error kind has one line saying what to do; a folder that is not a game version says "Choose a Minecraft
      version folder". Tests.
- [ ] `scripts/gate.sh fast` passes. E2E: a made-up version folder is imported and can be chosen for a profile.

## Out of scope
- APK files (T-151). Choosing the imported version for a profile by itself. Dropping a folder on the window.

## Context
- The section is T-139's, which is why this waits for it. The content tabs' Import button and its busy state are the
  pattern (T-116, useImport.ts, importText.ts).
- `versions_import` (T-147) answers `{name}` or null, and these kinds: `not_a_version`, `already_installed`, `busy`,
  `no_space`, `folder_unwritable`, `disk` (the picked folder cannot be read), `changed` (it changed during the copy),
  `uncopyable` (a link or an odd name inside it), `too_large`, `own_folder` (it is in bmac's versions folder or holds
  it).
- For E2E, a debug build reads the folder to pick from the text file that `BMAC_PICK_FOLDER` names.
- `uncopyable` also comes back when `lib`, `assets` or `AndroidManifest.xml` is of the wrong type (a file for a folder
  or the reverse), so its line must not claim to know what is wrong inside the folder.
- Before the next install on a Mac the main session checks the real folder panel by hand, and the content tabs' panel, whose code T-147
  moved: picking, Cancel, and quitting with it open.

## Log

Build (Sonnet 5.6), review (Opus 5.6): PASS twice; E2E: PASS, three full runs in a row. Merged without the hand check of the real folder panel, because the screen was in use; it is still open, for the content tabs' panel too. Known: after a page reload during an import the buttons look ready, answer busy, and the list is not read again when the import ends.
