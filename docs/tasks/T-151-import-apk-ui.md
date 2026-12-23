---
id: T-151
title: Import game APK files from Settings
milestone: M3b
area: ui
status: todo
depends_on: [T-150, T-148]
e2e: true
paths:
  - ui/src/ipc/versions.ts
  - ui/src/ipc/versions.test.ts
  - ui/src/library/**
---

## Goal
The Import button in Settings also takes APK files.

## Acceptance
- [ ] `versionsImportApks(): Promise<string | null>`, rejections as a typed kind. Tests.
- [ ] Import opens a menu with "Version folder" and "APK files", usable by keyboard, focus back on the button after
      either. Tests.
- [ ] Each error kind has one line saying what to do; a missing split says which file to add in the player's words.
      Tests.
- [ ] `scripts/gate.sh fast` passes. E2E: fixture APKs are imported and the version is in the list.

## Out of scope
- Dropping APK files on the window.

## Context
- Blocked with T-149 on Nasir's answer to ADR-002 question 2. The design pass (T-152 to T-154) does not wait for this
  task; if it lands later, it does its own check of the menu against T-154's list.
- Not verified before this task: that a real `split_install_pack.apk` names itself `install_pack` in its manifest. If it
  does not, every real APK import is refused as incomplete. `bmac apk info` on a real file settles it.
- Open for Nasir: an APK import checks that the account may download the version the files claim to be, not that the
  files are genuine, so a changed APK's code would run at the next launch. Two ways to close it in launcher-core: check
  the APKs' signature against the game's known signing certificate (also right for files made for another device), or
  compare them with the sizes and digests in Google's offer (refuses those). Ask before this button is merged.

## Log
