---
id: S-15
title: Lay out how the files 1.26.71.1 needs beyond the engine reach a player's Mac (ADR-015)
milestone: M1
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-015-*.md
  - docs/manual/M1-launch-files.md
---

## Goal
Nasir can decide, from one ADR, how each file 1.26.71.1 needs beyond the engine build gets into bmac's launch-files
folder on a player's Mac. Developers have a manual page to fill that folder on their own Mac until he decides.
Time box: one sitting. The ADR stays `Status: proposed`, flagged for Nasir. No product code. Nothing is downloaded,
copied or built during the spike.

## Acceptance
- [ ] ADR-015 covers each file in the layout below (`mvk-angle` set, compatibility mod, PlayFab 1.9.5, `libmaesdk.so`
      from 1.26.0.2). For each it gives source, licence as stated, size, sha256 where known, and options. Options
      cover at least: bmac fetches it by hash, bmac builds it from source, the user supplies it, and bundling it
      (M6). Each option lists its ADR-005, ADR-010 or ADR-011 question.
- [ ] The compatibility mod: the exact source (repository, commit or pull request head), the build command, and the
      source change that widens its version window to 1.26.71.1, all in prose, so a rebuild needs no scratch file.
      Also whether a Riftal-Games repository should carry it, as T-053 did for the engine. That is a public act, so
      it is flagged for Nasir, not done.
- [ ] `libmaesdk.so`: the cost of keeping all of 1.26.0.2 (933.6 MB) against fetching one library, and whether bmac
      may download 1.26.0.2 without asking. Both are flagged for Nasir.
- [ ] `docs/manual/M1-launch-files.md`: dev-only steps that fill the launch-files folder on a developer's Mac from
      copies they already have, with a sha256 check per file. It names where each copy came from in S-10 to S-14
      (shortened paths, as those docs do). It says that the steps run only with Nasir's go-ahead, and that nothing
      goes into a repository.
- [ ] ADR-015 ends with numbered questions for Nasir. `git diff --stat main...HEAD` lists only files in `paths`.

## Out of scope
- Deciding any of it. Writing the fetch, build or bundling code (follow-up tasks once Nasir answers).
- Older versions' graphics (the Metal ANGLE of S-8): latest release first.

## Layout bmac looks in (same as T-055)
```text
<data dir>/launch-files/
  mvk-angle/libEGL.dylib, libGLESv2.dylib, libMoltenVK.dylib, MoltenVK_icd.json
  mods/libmcpelauncher-updates.so
  mods/patches/libPlayFabMultiplayer.so
<data dir>/versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so   (a game version bmac downloads; stays there)
```
`mods/` must not hold `patches/v1.26.0.2/`. The mod copies that folder's libraries into the game folder
(docs/upstream/latest-release.md, "What the public source does", step 3).

## Context
- ADR-001 ("Where the binaries come from": `mvk-angle.zip`, Edge-derived ANGLE, MoltenVK 1.4.1), ADR-005 (all
  shipping questions open), ADR-010 (options and follow-up 6), ADR-011 (items 5 to 8, and the mixing-versions terms
  question), ADR-013 (decision 2 and disk cost), ADR-014.
- Hashes: docs/upstream/latest-release.md ("The MoltenVK set") and latest-release-run.md ("Downloads").
- Rules from S-11 to S-14 hold: no prebuilt mod binary is ever run, and the mod's Google Play part stays compiled out.
- The scratch copies from S-10 to S-14 may have been cleared. Say which ones the manual page can still point to and
  which need a rebuild or a fresh copy.
- The repo is public: no personal paths or names.

## Log
- 2026-12-19 Nasir allowed the local test copies in `<data dir>/launch-files/` (done by the main session). How the
  files reach other players is still his call after this spike.

## Result
Merged 7df910d (2026-12-19). ADR-015 (proposed) lays out, per file, fetch/build/user-supplies/bundle with the
licence and terms question each raises, and ends with 8 questions for Nasir; nothing decided. The dev manual page
`docs/manual/M1-launch-files.md` checks the local copies by hash (all seven OK on this Mac).
