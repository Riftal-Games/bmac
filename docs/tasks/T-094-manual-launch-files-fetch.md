---
id: T-094
title: Point the developer manual at bmac launch-files fetch
milestone: M3b
area: docs
status: done
depends_on: [T-082, T-086]
e2e: false
paths:
  - crates/launcher-core/src/launch/mod.rs
  - docs/manual/M1-launch-files.md
---

## Goal
A developer on any Mac fills the launch-files folder with one command that fetches every file by hash, and nothing
on the page copies from an installed upstream launcher or a spike's scratch folder.

## Acceptance
- [x] The steps are: build the engine, sign in to Google with your own account that owns the game,
      `just bmac launch-files fetch`, then `just bmac launch <id> --check` printing `ready`. Each step says what it
      downloads and from where (upstream's `mvk-angle.zip`, Microsoft's PlayFab release, the Riftal-Games mod
      release, the one library from 1.26.0.2 through Google Play).
- [x] No step copies from `/Applications/...`, `<scratch>` or an installed 1.26.0.2. The sha256 table matches the
      recipe (the mod's release hash, the substitute's new path).
- [x] The page says others may run it (ADR-015 decision 6), that nothing from it goes into a repository, and how to
      undo it. No personal path or name.
- [x] Live, run by the main session: the page followed on a temp `BMAC_DATA_DIR` ends with `ready` (paste the last
      lines).
- [x] `git diff --stat main...HEAD` lists only the page.

## Out of scope
- Code. Other versions' launch files.

## Context
- ADR-015 decision 6: graphics files come from upstream's zip by hash, never copied from an installed launcher.
- T-085 already moved the substitute's path on this page; T-086 changed the launch refusal to name the command.

## Log
- 2026-12-19 From T-082: also update the mod rows (bmac-1, e86e24c3…, 1,002,672 bytes) and the `WrongBuild` doc in crates/launcher-core/src/launch/mod.rs ("not an arm64 ELF"); paths widened to that file.
- 2026-12-21 Builder: page rewritten around `just bmac launch-files fetch`; launch/mod.rs needed no change (the
  `WrongBuild` doc was already fixed). Review PASS; fixes: the trial `BMAC_DATA_DIR` and its 63-byte limit,
  `google setup` for the check-in, the signed-out **Sign in** button, terms accepted only by the account's owner,
  `downloads/.launch-files/` always stays, version and profile removal, undo limited to what the page made, the
  Keychain prompt on unsigned builds.

## Result
Merged 164af5f (2026-12-21), full gate PASS. Live, main session, with `BMAC_DATA_DIR="$HOME/bmac-trial"` and the
account already signed in: `just core` printed the cached engine; `google status` printed `signed in`;
`google setup` printed `device checked in` and `terms: accepted or not required`; `launch-files fetch` fetched the
PlayFab zip, `mvk-angle.zip`, the mod and `libmaesdk.so` and printed `ready`; `versions download 1.26.71.1` planned
`12 files, 1065.0 MB` (no launch files, already in place); `profiles create` printed `p2`; `launch p2 --check`
printed `ready`; the page's `shasum -a 256 -c` block printed OK for all 7 files. Undo: the trial folder (1.3 GB) was
moved to the Trash.
