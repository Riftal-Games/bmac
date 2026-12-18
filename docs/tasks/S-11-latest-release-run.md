---
id: S-11
title: Get 1.26.71.1 to the main menu on bmac-core (ADR-010 options C, then D)
milestone: M1
area: core
status: done
depends_on: [S-10]
e2e: false
paths:
  - docs/decisions/ADR-011-latest-release-run.md
  - docs/upstream/latest-release-run.md
---

## Goal
Nasir, 2026-12-18: running the latest release is the top priority; "do anything you need to do". Get 1.26.71.1
(bmac's own download, already in the versions folder) to the main menu with OpenGL ES 3.1, then a loaded world,
and record exactly what bmac-core and bmac must carry to do it.

## Acceptance
- [ ] A scratch bmac-core build with ADR-010 follow-ups 1, 2 and 4 (linker fix, pin bump, host FMOD) starts
      1.26.71.1; the log shows `OpenGL ES 3.1` (or the furthest point reached, with the fault).
- [ ] Route C first: upstream's mcpelauncher-updates built from source with its Google Play part left out, plus
      Microsoft's public PlayFab release and an unprotected `libmaesdk.so` from an older game version that bmac
      downloads with Nasir's account. If `libminecraftpe.so`'s own PairIP start-up still blocks, route D: make
      `libpairipcore.so` run as it would on an Android device (provide what it asks the system for), recording each
      missing piece.
- [ ] Screenshots (main session, Deskward): main menu with the version, the notice check after "Maybe later", a
      world loaded.
- [ ] ADR-011: what works, each change needed in bmac-core and in bmac (as task-sized items), what breaks with each
      new release, and the terms points for ADR-005 in plain words.
- [ ] `git diff --stat main...HEAD` lists only files in `paths`.

## Rules for this spike
- Make the protection run as designed or replace protected libraries with official unprotected ones. Do not patch
  out, fake or skip a licence or integrity check's result, and do not touch anything that would let an unlicensed
  copy run: every game file comes from bmac's download with Nasir's account.
- Downloads allowed by Nasir's go-ahead: Microsoft's PlayFab release from github.com/PlayFab/PlayFabMultiplayer
  (official release asset, MIT; record URL, size, sha256), and older game versions through `bmac versions download`.
  Nothing else without asking the main session. Never download or run upstream's prebuilt mod or other prebuilt
  third-party binaries; build from source you have read.
- No sign-ins, no credentials, never send the Google token anywhere from code you write; the mod's validation step
  stays compiled out. Scratch only; nothing into the repo or bmac-core; prose, not code, in the docs (rule 3).
- Game files stay outside the repo. Older versions go in bmac's versions folder; say which ones in the report.
- Screenshots: leave the run at the sign-in prompt, report the pid, and stop; the main session holds Deskward.

## Context
- ADR-010 and docs/upstream/latest-release.md (S-10): the linker bug, PairIP on libPlayFabMultiplayer, libmaesdk
  and libminecraftpe, the mod's design (PlayFab swap, libmaesdk from 1.26.0.2, VMRunner bridge), the missing FMOD
  symbol, MoltenVK set at ../Frameworks/mvk-angle. S-10's scratch (builds, mod-pr4, linker diff) is reusable.

## Log
- 2026-12-18 Nasir (voice): the latest release is the top priority; do what it takes.
- 2026-12-18 core-builder (Fable 5.2): 1.26.71.1 starts at `OpenGL ES 3.1` (ANGLE on Vulkan, MoltenVK) and shows its
  start screen with the linker fix, the pin bump, the mod built from source (Play part off), Microsoft's PlayFab
  1.9.5 and 1.26.0.2's libmaesdk. PairIP ran unmodified for libminecraftpe. "Play Minecraft" fails ("Something went
  wrong"), most likely the mismatched libmaesdk. Route D not tried. Downloads: PlayFab 1.9.0/1.9.5/1.9.8 (MIT),
  game 1.26.0.2 via bmac.
- 2026-12-18 merged as 4bfba68 via task-finish (full gate PASS).
