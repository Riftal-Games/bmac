---
id: S-18
title: Find which graphics options change 1.26.71.1 when bmac sets them (ADR-018)
milestone: M2
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-018-*.md
  - docs/upstream/client-cli.md
---

## Goal
ADR-018 names the graphics options bmac can set before a launch that visibly change 1.26.71.1, tested one at a time.
Time box: one sitting. No product code.

## Acceptance
- [ ] ADR-018 has a row per option: the file and key, what was set, what was measured in the running game, and offer
      or drop. At least: the client's `fullscreen`, `vsync` and `scale`, and `options.txt`'s `graphics_mode` 0 against
      1, frame rate limit and render distance, under the key names a real file has.
- [ ] For `fullscreen`: entering, leaving, and quitting from fullscreen each work or fail (evidence), and what
      `mcpelauncher-client-settings.txt` holds afterwards.
- [ ] For `vsync`: frames per second with it on and off. No difference means drop.
- [ ] For each option to offer: who else writes the file (the game, the client), when, and so where bmac keeps the
      value and when it writes it without losing the player's other settings.
- [ ] The ADR ends with the list T-140 builds and any question for Nasir. `git diff --stat main...HEAD` lists only the
      two docs.

## Out of scope
- Window size (T-131). Vibrant Visuals: the client forces `graphics_mode` down to 1 on 1.26.10 and later. Changing the
  engine; an option that needs an engine change is listed as dropped, with the reason.

## Context
- Settings file: `mcpelauncher-client-settings.txt` in the profile's data folder, `key=value`; the client rewrites the
  whole file when it saves (`src/settings.cpp` in the client).
- `fullscreen` is applied when the window's callbacks are made (`src/window_callbacks.cpp`). The window library has a
  comment saying fullscreen misbehaves on newer macOS (`game-window/src/window_glfw.cpp` at the root of the bmac-core
  checkout, not in the client's `src/`), so test it, do not assume it.
- `vsync` reaches the window only from `src/imgui_ui.cpp`; the game's own swap interval call is commented out in
  `src/fake_egl.cpp`.
- `scale` also scales the screen density the game is told (`src/jni/main_activity.cpp`), so it may change the game's
  interface size.
- `options.txt` is at `games/com.mojang/minecraftpe/options.txt` in the profile's data folder (client-cli.md). The
  game may read some of these from its own settings screen, which the player has already.
- The pinned engine's checkout is `~/Library/Caches/bmac/core/<commit>/src`; the client's files named above are under
  its `mcpelauncher-client/`.
- Real launches: a debug build with `BMAC_DATA_DIR` set to a test data folder (absolute path of at most 63 bytes) that
  holds copies (`cp -cR`) of the real `versions/1.26.71.1` and `launch-files` and a throwaway profile, never the real
  data folder.
- Screenshots of the game need Screen Recording permission; without it, measure another way and say how.
- A launch from a test data folder repoints a link in the shared engine cache (`link_angle`). Do not run one while a
  game runs from the real data folder, or set `BMAC_CORE_CACHE` to a scratch copy of the engine.

## Log

Spike (Opus 5.6), review (Fable 5.2): PASS. ADR-018 recommends offering no graphics option: the useful ones are in the game's own settings, and turning vsync off shows no more frames. After the review the ADR also names a sharp full screen that needs no engine change, and the keys that were not tried.
