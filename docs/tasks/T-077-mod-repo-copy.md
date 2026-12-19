---
id: T-077
title: Copy mcpelauncher-updates into Riftal-Games with a bmac branch for 1.26.71.1
milestone: M3b
area: core
status: done
depends_on: []
e2e: false
paths:
  - (Riftal-Games) new repository mcpelauncher-updates
  - docs/upstream/compat-mod.md
---

## Goal
Riftal-Games/mcpelauncher-updates is a standalone copy of upstream's mod with pull request 4 kept as a branch, and a
`bmac` branch that preloads PlayFab for 1.26.71.1 and holds no Google Play code at all.

## Decided
- 2026-12-19 Nasir (ADR-015 decision 2): Riftal-Games keeps its own copy: `main` plus `refs/pull/4/head` as a branch,
  and a `bmac` branch with the window bound and the Google Play validation sources removed, not only compiled out.
  Creating the public repository is approved.

## Acceptance
- [ ] Riftal-Games/mcpelauncher-updates exists, public, as a standalone copy (not a fork) of
      minecraft-linux/mcpelauncher-updates with its branches, tags and history, as T-053's "copy" kind. Its README
      gains one line crediting upstream and its MIT licence; GitHub Actions is off. Paste `git ls-remote` of both
      repositories' `refs/heads/*` and `refs/tags/*`.
- [ ] Branch `pr-4` points at `145560d04678cbc9dc7e9ee21476f3be2bc8d501` (paste `git ls-remote ... refs/heads/pr-4`).
- [ ] Branch `bmac`, the default branch, sits on `pr-4` with one commit per concern, each giving its reason: (1) the
      outer `androidAndChromeOSIntelArm64` check's upper bound in `src/main.cpp` set to `2607102`, so the PlayFab
      preload covers releases up to 1.26.71.1 and no later; (2) `src/validation.hpp`, the
      `MCPELAUNCHER_UPDATES_VALIDATE` option and everything only it uses removed, including the vendored
      Google-Play-API and protobuf if nothing else links them. Paste `git grep -n -i -E 'checkin|acceptTos|tos_token|
      google'` on `bmac` (README lines only, or none).
- [ ] The arm64 build of ADR-015 section 2, minus the removed options, succeeds on `bmac` and prints
      `android-arm64/libmcpelauncher-updates.so`. Paste the last lines. The spike instrumentation (`S-11 preload`,
      the `patches/libmaesdk.so` preload) is not in the tree (`git grep -n "S-11"` prints nothing).
- [ ] Every new commit uses a GitHub noreply address, never a personal e-mail (paste
      `git log --format='%an <%ae>' pr-4..bmac`). docs/upstream/compat-mod.md records the repository, both branches,
      each commit with what it changes, and the licences as stated.

## Out of scope
- The reproducible build script and the release (T-078). Any change to bmac's code. Upstream's prebuilt releases
  (never fetched or run, S-11 rule).

## Context
- ADR-015 section 2: exact source, build commands, "The version window" (1.26.71.1 is code 972607101, offset
  2607101; S-11 used `2799999`), "A Riftal-Games repository for the mod's source".
- docs/upstream/core-build.md, "Engine repositories": how T-053 made copies. Pull-request refs are not copied by a
  mirror push; `git fetch origin refs/pull/4/head:refs/heads/pr-4` gets them.
- The pushing machine's pre-push hook rejects some unsigned commits (core-build.md, "What the copies leave out"). Sign
  the new commits if it asks; never bypass the hook.
- The upstream README's "Untested" and anti-piracy lines stay.
- No personal paths, names or e-mails in commits or docs. The repo is public.

## Log
- 2026-12-19 Nasir: agents may download the mvk-angle and PlayFab 1.9.5 zips from GitHub for this work; mod window only up to 1.26.71.1 (2607102); remove the vendored Google-Play-API and protobuf if only validation uses them; if the zip graphics files differ, switch to them after a world-load check. Launch-files row label stays "Other files" in profileText.ts (Nasir can change it).

## Result
Merged (2026-12-19). github.com/Riftal-Games/mcpelauncher-updates: public, not a fork, default branch `bmac`, Actions
off. Branches `main` 72ea6fd and `enable-file-picking` (upstream's), `pr-4` 145560d, `bmac` 8d53e9c: window bound
2607102, validation code removed, vendored Google-Play-API and protobuf removed, README credit. The arm64 build has
no validation symbols; NEEDED is libm, libdl, libc. A smoke launch of p2 with it passed. History keeps upstream's
old Windows DLLs and its pre-2021 GPL licence file (recorded in docs/upstream/compat-mod.md). Notes for T-078 in its
Log (STANDALONE=ON, strip, reproducible hash).
