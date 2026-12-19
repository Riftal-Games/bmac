---
id: T-053
title: Move every engine submodule into Riftal-Games and carry the patches as commits
milestone: M1
area: core
status: done
depends_on: [T-051]
e2e: false
paths:
  - (Riftal-Games) one new standalone repository per engine submodule, nested ones included
  - (bmac-core repo) .gitmodules, submodule pins, patches/** (removed), bmac-prepare.sh, README.md
  - core.lock
  - scripts/fetch-core.sh
  - docs/upstream/patches.md
  - docs/upstream/core-build.md
  - docs/upstream/xbox-sign-in.md
  - docs/upstream/licenses.md
  - crates/signin-window/**
---

## Goal
The engine builds only from Riftal-Games repositories. Every repository bmac-core pulls in (31 direct submodules and
any nested ones, such as the linker's bionic) has a standalone copy in Riftal-Games with its full history, and
bmac-core's changes sit as ordinary commits in those copies instead of patch files.

## Decided
- 2026-12-19 Nasir: bmac maintains its own engine; upstream is no longer maintained and no pull requests go back.
  Everything lives in Riftal-Games. Copy what is needed as standalone repositories (not linked to upstream, like
  PocketMine-MP), and do not point at upstream URLs.
- 2026-12-19 Nasir, on the builder's licence stop: the two repositories holding FMOD binaries are not mirrored.
  `mcpelauncher-mac-bin` becomes a new repository with only its non-FMOD files and no upstream history;
  `mcpelauncher-linux-bin` (Linux only) is dropped. The nine repositories with no licence file become GitHub forks
  in Riftal-Games (covered by GitHub's terms); the rest are standalone copies.
- 2026-12-19 Main session: three old upstream tags are not copied (engine-imgui `v1.84.1`, `v1.84b`; engine-SDL
  `release-2.0.4`). A pre-push hook refused them and no pinned commit needs them; Nasir may push them by hand.

## Acceptance
- [ ] Each submodule repository, nested ones included, exists in Riftal-Games as a standalone public repository
      with upstream's branches, tags and history, and a README line crediting the upstream project and licence.
      List them all in docs/upstream/core-build.md.
- [ ] bmac-core's `.gitmodules` uses absolute Riftal-Games URLs only; nested submodules point at Riftal-Games too.
      `git submodule update --init --recursive` from a clean clone contacts no other GitHub owner (paste the
      fetched URLs).
- [ ] Each patch from `patches/` is a commit in its repository, one concern per commit, with its reason in the
      message; `patches/` and the apply step are gone; docs/upstream/patches.md lists repository and commit.
- [ ] `core.lock` points at the new bmac-core commit; `scripts/fetch-core.sh` builds it from a clean cache, and
      1.26.71.1 reaches its start screen on that build (main session checks a world).
- [ ] The client reads the sign-in window's stdout to EOF instead of one 1024-byte read
      (`src/xal_webview_qt.cpp`), and `crates/signin-window` lifts its 1024-byte line limit to match (T-054 log).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The third-party libraries bmac-core does not take as submodules. Detaching bmac-core itself from GitHub's fork
  network (needs GitHub support; ask Nasir first).

## Context
- T-050 and T-051 (patches and prepare script), docs/upstream/core-build.md (the URL rewrite it replaces).

## Log

## Result
Merged bbbefcc (2026-12-19), full gate PASS; bmac-core `ng` fast-forwarded to 78b6289. 32 repositories in
Riftal-Games (22 standalone copies, 9 forks of the unlicensed ones, a new FMOD-free `mcpelauncher-mac-bin`);
`linux-bin` dropped; a fresh recursive clone contacts only Riftal-Games. The patches are commits on `bmac`
branches (client, core, libc-shim, android_bionic, linker); `patches/` and `bmac-prepare.sh` are gone. The client
reads the sign-in result to EOF and no longer echoes it in errors; the helper's limit is 64 KiB. Live on
78b6289: a Creative world loaded and Nasir signed in. Not checked: sound without the host FMOD library. Three old
tags waived (Decided).
