---
id: T-151
title: Import game APK files from Settings
milestone: M3b
area: ui
status: done
depends_on: [T-150, T-148, T-164, T-165]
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
- `versions_import_apks` (T-150) resolves to `{name}` or null and rejects with an object, `{kind, file}`, not with a
  string like the other commands; the usual wrapper would turn every failure into "unknown". `file` is set only for
  `missing_apk` and holds the name a download gives that APK (`fileLabel` in downloadText.ts knows them).
- Its own kinds: `missing_apk`, `mixed_apks`, `bad_apk`, `other_app`; from the licence check `not_signed_in`,
  `terms_not_accepted`, `not_offered`, `network`, `unusable`, `refused`, `store`; the rest as for a folder import.
- The APK import needs a signed-in account whose setup is done, as Download does. Show what blocks it in the same way.
- After the panel closes an import cannot be cancelled, and with no answer from Google it can take minutes to give up.
- For E2E the APKs to pick are listed in the file that `BMAC_PICK_FILES` names. The hand check of the real panel covers
  the `.apk` filter and picking several files.
- Answered (Nasir, 2026-12-24): APK files need Minecraft's own signature. T-164 builds the check and its kind,
  `not_genuine`; this task then gives that kind a line and signs the E2E spec's made-up APKs. It merges after
  T-165, as until then every APK is refused.

## Log

Build (Sonnet 5.6), review (Opus 5.6): FAIL (the terms line went stale, and its step had no button in Settings), then PASS twice. Left for T-152: when the Google Play line shows. Left for T-154: focus after a sign-out during Retry. Still to do: E2E, for which the screen must be unlocked, Nasir's answer about APKs that are not genuine, then the merge.

E2E (Sonnet 5.6): PASS. New spec apk-import (8 tests), version-import follows the menu and covers the signed-out state; the whole suite passes (14 of 14 files), each of the two specs three times in a row. Not covered in the app: a missing asset pack split, terms not accepted, no network, the off state while a download runs. Still to do: Nasir's answer about APKs that are not genuine, then the merge.

After T-164 and T-165: a line for files Minecraft did not sign, and import wording for the item and the line under Import (Sonnet 5.6); review (Opus 5.6): PASS. E2E signs its made-up APKs and proves that an unsigned set and a changed file are refused without asking Google: 14 of 14 files, the two import specs 3 of 3 alone. The genuine base APK and its ten config splits carry the pinned certificate (apksigner). Not checked: the real file panel, an import of genuine files with a real account, what split_install_pack.apk calls itself.

The genuine install pack names itself `install_pack` (bmac's reader, on the manifest at the start of the partly downloaded file), as the import expects.

2026-12-24, by hand with the real macOS panel (debug build of 1189997, stand-in Google, made-up APK files): only .apk files can be picked, and a base and a split picked together import. Not checked: Minecraft's own APK files and a real account.
