---
id: T-131
title: Open a profile's game at the window size saved in the profile
milestone: M2
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/launcher-core/src/profiles/**
  - crates/launcher-core/src/launch/mod.rs
  - crates/launcher-core/src/launch/tests.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
  - src-tauri/src/profiles/tests.rs
  - src-tauri/src/content/tests.rs
---

## Goal
A profile can hold a window size, set with `bmac profiles set-window`, that its game opens at.

## Acceptance
- [ ] `cargo test -p launcher-core profiles::` passes with: a schema 1 file is read with every id, name, version and
      `next_id` kept and no window size; the next write makes it schema 2; a schema 3 file is refused and left byte
      for byte.
- [ ] `bmac profiles set-window <id> <width> <height>` saves a size from 640x360 to 7680x4320 and refuses any other;
      `bmac profiles set-window <id> --default` clears it. `profiles list --json` shows it as
      `"window":{"width":1600,"height":900}` or `null`.
- [ ] `bmac launch <id> --dry-run` prints `-ww 1600 -wh 900` for that profile and `-ww 1280 -wh 720` for one without a
      size.
- [ ] In a test data folder, a real launch of 1.26.71.1 at 1600x900 opens a game window with a 1600x900 content area
      (say how it was measured). `shasum` of the real `profiles.json` is the same before and after the task.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The Tauri command (T-132) and UI (T-133). Fullscreen and graphics (S-18). Remembering a size the player drags to.

## Context
- Every `bmac` run of this task, `set-window` and the smoke launch included, is a debug build with `BMAC_DATA_DIR` set
  to a test data folder (absolute path of at most 63 bytes) that holds copies (`cp -cR`) of the real
  `versions/1.26.71.1` and `launch-files` and its own profiles. An unmerged build must never write the real
  `profiles.json`: every build from main refuses a newer schema. Run no release build: it ignores `BMAC_DATA_DIR`.
  Leave `HOME` alone: the engine cache is found through it.
- The size flags reach the window in the source: the client's `src/fake_looper.cpp` hands them to `glfwCreateWindow`
  in `game-window/src/window_glfw.cpp`, at the root of the bmac-core checkout. They are fixed today in `WINDOW_WIDTH`
  and `WINDOW_HEIGHT` (launch/mod.rs). Units are points, so a Retina screen draws twice as many pixels.
- Tests that use schema 2 as the "newer" file and need a higher number now: crates/launcher-core/src/profiles/tests.rs,
  crates/launcher-cli/tests/profiles.rs, src-tauri/src/profiles/tests.rs and src-tauri/src/content/tests.rs.
- profiles/mod.rs states the schema rule: every new field bumps `schema`, and the build that bumps it upgrades older
  files on read. `Profile` and `Store` refuse unknown fields; keep that.
- An older bmac refuses a schema 2 file and leaves it as it is. That is the existing rule, not a new one.
- `Profile` is also what the Tauri commands return, so src-tauri/src/profiles/tests.rs changes with it. The UI's
  `toProfile` copies only the fields it knows.
- A launch from a test data folder repoints a link in the shared engine cache (`link_angle`). Do not run one while a
  game runs from the real data folder, or set `BMAC_CORE_CACHE` to a scratch copy of the engine.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, no blocking findings. A profile set to 1600x900 opened a 1600x900 content area, one without a size 1280x720. A copy of a real schema 1 file kept every id, name, version, order and `next_id`; an older build refuses a schema 2 file and leaves it as it is. Full gate PASS.
