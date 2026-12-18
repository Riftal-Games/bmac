---
id: T-051
title: Show the profile name as the game window title and hide the engine's menu strip
milestone: M1
area: core
status: done
depends_on: [T-050]
e2e: false
paths:
  - (bmac-core repo) patches/**
  - core.lock
  - docs/upstream/patches.md
  - docs/upstream/client-cli.md
  - docs/upstream/core-build.md
---

## Goal
The game window's title is a string bmac passes at launch (the profile's name), and the engine's in-window
"File Mods View Video Help" strip is hidden unless a developer flag turns it on. Split from T-049; waits for T-050
because both change bmac-core's patches.

## Acceptance
- [ ] A client flag (or environment variable) sets the window title; recorded in client-cli.md and patches.md.
- [ ] The menu strip is hidden by default and shown with a developer flag; recorded the same way.
- [ ] `core.lock` points at the new bmac-core commit; `scripts/fetch-core.sh` builds it (tail pasted).
- [ ] Deskward screenshot of a running game with the title set and no strip (main session takes it).
- [ ] `scripts/gate.sh fast` passes.

## Also carry (T-050 review)
- bmac-core README: edit patches by committing each in the prepared submodule and using `git format-patch`, so two
  patches on one file stay separate.
- `03-httpclient-jni-binding.patch`: open `libHttpClient.Android.so` with `RTLD_NOLOAD`, so only a copy the game
  loaded is used.
- `bmac-prepare.sh`: check each `patches/<dir>` is a submodule root before applying.

## Context
- T-049 (decided naming), ADR-001, docs/upstream/client-cli.md (game-window sets the title today).

## Log

## Result
Merged 46bb49a (2026-12-19), full gate PASS. bmac-core `ng` fast-forwarded to 47d4314: `--window-title`/`-wt`,
the menu strip hidden unless `--menubar`/`-mb`, `RTLD_NOLOAD` for the HTTP binding, the patch-dir check, and a
rewritten README. Live through the helper bundle: title "Survival", menu bar "bmac", no strip. Not yet checked on
this pin: a world load and a server join after the `RTLD_NOLOAD` change (T-054's next live run), `--menubar`.
Passing the profile name is for the M1 launch task.
