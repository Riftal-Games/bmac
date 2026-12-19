---
id: S-16
title: Record what the graphics and PlayFab archives hold and which hosts serve them (ADR-016)
milestone: M3b
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-016-*.md
---

## Goal
One ADR gives the facts T-080 and T-081 compile in for upstream's `mvk-angle.zip` and Microsoft's PlayFab 1.9.5 zip:
each host a download touches, whether those hosts answer ranged requests, each zip's entries, and whether the four
`mvk-angle` files in the zip are byte for byte the set the recipe checks today. Time box: one sitting. No product
code.

## Acceptance
- [ ] ADR-016 has a row per archive: the release URL, every host in its redirect chain with the status each answered
      (`curl -sIL`, hosts and paths only; the signed query strings of GitHub's asset redirects are never recorded),
      `Content-Length`, and whether the final host answers `Range: bytes=0-0` with `206`. The archive's size and
      sha256 match ADR-015's table (paste `shasum -a 256` and `stat -f %z`).
- [ ] Each zip's entry list (`unzip -Zv` reduced to name, method, compressed and uncompressed size) and the sha256
      of each entry bmac extracts: `bin/arm64-v8a/libPlayFabMultiplayer.so`, and the four `mvk-angle` files under
      whatever path the zip gives them.
- [ ] For each of the four `mvk-angle` files, whether it equals the recipe's constant in
      crates/launcher-core/src/launch/recipe.rs. If any differs, the ADR names it and asks Nasir which set the recipe
      takes, and T-081 waits for the answer.
- [ ] Whether either zip carries a licence file, and the path and licence of the PlayFab repository's `LICENSE` at
      tag v1.9.5.
- [ ] The ADR ends with the allowed-host list for T-080 (one line per host) and any questions for Nasir.
      `git diff --stat main...HEAD` lists only the ADR.

## Out of scope
- Any code. The mod's release host (T-078 publishes it; it is a GitHub release like these). Google Play's hosts
  (T-086 uses the plan's URLs under the existing download rules).

## Context
- ADR-015: the file table and "Release archives with known hashes"; decisions 3 and 5 (bmac fetches both archives
  by hash). Its graphics row says the installed upstream app's copies were "not byte-compared with the zip", which
  is the open fact here.
- Downloads go into the session scratch area, each archive in its own new empty folder, never into the repo. Unzip
  with `unzip` or `zipinfo` only; run nothing from the archives (hard rule 1 does not apply, as neither is a game
  file, but nothing from them is committed either).
- Releases: minecraft-linux/angle tag `mvk-angle-exp1`, asset `mvk-angle.zip`; PlayFab/PlayFabMultiplayer v1.9.5,
  asset `Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip` (latest-release-run.md, "Downloads").

## Log
- 2026-12-19 Nasir: agents may download the mvk-angle and PlayFab 1.9.5 zips from GitHub for this work; mod window only up to 1.26.71.1 (2607102); remove the vendored Google-Play-API and protobuf if only validation uses them; if the zip graphics files differ, switch to them after a world-load check. Launch-files row label stays "Other files" in profileText.ts (Nasir can change it).

## Result
Merged 5efaf43 (2026-12-19), ADR-016. Both archives match ADR-015's hashes; the four graphics files in upstream's zip
are byte for byte the set the recipe checks, so the recipe stays. GitHub serves both through one redirect to
release-assets.githubusercontent.com, with ranges supported. PlayFab v1.9.5's tag has no licence file (MIT was added
on main in 2026-08); Nasir: proceed, showing the repository's MIT text. Allowed hosts: github.com,
release-assets.githubusercontent.com, objects.githubusercontent.com.
