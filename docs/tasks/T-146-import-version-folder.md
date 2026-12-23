---
id: T-146
title: Import a game version folder with bmac versions import
milestone: M3b
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/src/version_import/**
  - crates/launcher-core/src/install/mod.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
---

## Goal
`bmac versions import <folder>` copies an extracted game version the user already has into bmac's versions.

## Acceptance
- [ ] The name comes from the folder's `AndroidManifest.xml`, not from the folder's own name. A folder whose manifest
      is not one of the game's packages, or that lacks the arm64 game library, is refused. Tests with made-up folders.
- [ ] Only `AndroidManifest.xml`, `assets/` and `lib/arm64-v8a/` are copied. The source is never changed. Links inside
      it are refused, and the limits an APK extraction has on files and bytes hold. Tests.
- [ ] An installed version is refused as already installed; a failed or killed copy leaves no version folder that
      lists as installed. Tests.
- [ ] A copy of an installed 1.26.71.1 folder, imported into an empty test data folder, is listed by `bmac versions
      installed` (output pasted without paths).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- APK files (T-149, which waits on Nasir). The app (T-147, T-148). Finding upstream's folder by itself. Launch files:
  the profile header already offers to download those that are missing (T-089).

## Context
- ADR-002, option A, which its Decision 1 says needs no answer from Nasir. The copy keeps bmac's own folder, so
  ADR-002's question 3 (sharing upstream's folder) does not arise.
- Run `bmac versions import` from this task only as a debug build with `BMAC_DATA_DIR` set to a test data folder.
- Reuse from crates/launcher-core/src: `apk::extract` (`GAME_PACKAGES`, `GAME_LIBRARY`, `Limits`),
  `installed::is_complete`, and install/mod.rs's `make_room`, `plain_name`, `free_space` and its `.extract-` temp
  folder names, which a later run cleans up.
- `fs::copy` clones files on APFS, so a copy on the same volume takes little space.
- Before this task starts, the main session puts the next point to Nasir.
- Who may play: the app's Play asks for a signed-in Google account but does not ask Google whether it owns the game
  (ui/src/library/headerAction.ts), and `bmac launch` asks for none. For 1.26.71.1 the missing `libmaesdk.so` comes
  from Google Play, which refuses an account that does not own the game. A version folder that needs no launch files
  has no such check; do not add one here, it is part of what ADR-002 question 2 asks Nasir.
- Answered (Nasir, 2026-12-23): a version folder imports without an ownership check.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS. Accepted narrowing: links and special files are refused in what is copied (the manifest, lib, lib/arm64-v8a, assets) and ignored elsewhere in the folder, where nothing is opened. No imported version has been launched. A cloned file keeps com.apple.quarantine; the pinned engine's loader reads libraries instead of mapping them executable, and a C replica of those reads worked on a quarantined library. An executable file mapping of one hung, so check this again if the loader changes. Untested safeguards: the free-space refusal, the length checks of a byte copy, and the already-installed answer after a lost rename. From exFAT or FAT, ._ files are copied too.
