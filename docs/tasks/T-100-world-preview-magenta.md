---
id: T-100
title: Save real world previews instead of solid magenta
milestone: M1
area: core
status: done
depends_on: []
e2e: false
paths:
  - (mcpelauncher-client repo) src/fake_egl.cpp
  - (bmac-core repo) the mcpelauncher-client pin, README.md
  - core.lock
  - docs/upstream/**
---

## Goal
The world list in the game shows each world's preview picture, not a magenta tile.

## Acceptance
- [x] The cause is found and written in docs/upstream/ (which call produces the preview, and why it comes out magenta
      on ANGLE over MoltenVK).
- [x] After playing a world for a minute on 1.26.71.1, its `world_icon.jpeg` shows the world, and the game's world
      list shows it. Evidence: the file converted to PNG, and a screenshot of the list (taken by Nasir if the agent
      has no Screen Recording permission).

## Out of scope
- Previews of worlds saved before the fix: the game rewrites the icon the next time the world is played.

## Context
- Nasir, 2026-12-21, on the Mac Studio: both worlds ("Creative", "Survival") show magenta previews. Not blocking.
- The saved file itself is magenta: `profile-data/<profile>/games/com.mojang/minecraftWorlds/<world>/world_icon.jpeg`
  is 800×450 of a single colour (6430 bytes, the same for both worlds). So the capture is wrong, not the loading.
  Magenta is the engine's usual stand-in for a texture it couldn't read, so a framebuffer readback or render-to-texture
  path in the graphics stack (ANGLE over MoltenVK, mvk-angle) is the first suspect.
- Priority is the newest release only (1.26.71.1).

## Log
Cause (investigation, 2026-12-22): the game calls `glCopyImageSubDataEXT` with 15 arguments, so 7 ints go on the stack. Android arm64 gives each an 8-byte slot, Apple arm64 packs them 4 bytes apart, and `fake_egl.cpp` hands the game ANGLE's own macOS pointer. The copy into the readback texture does nothing, and a never-written Metal texture reads as magenta on the Mac tested. Reproduced and fixed with a wrapper in a standalone probe. Not proved: that the icon writer uses this copy at run time; the second Acceptance item decides that.
Fix: override `glCopyImageSubDataEXT` (and the plain and OES names) in `setupGLOverrides()` for Apple arm64. The sibling calls with the same mismatch are T-121.
Builder (client 8aad4b9, core 0d1f1fa, launcher 2f2ba3f): a wrapper for the three `glCopyImageSubData` names; the shipped object passes the probe for the EXT and OES names and the old one fails it. Smoke launch on 1.26.71.1 PASS. Review (Fable 5.2): PASS; both Acceptance items stay open until Nasir sees a real preview, since nothing yet proves the icon writer uses this copy. Client `bmac` and core `ng` fast-forwarded. Steps for Nasir: docs/upstream/world-preview.md.
a1610bc Merged the launcher's pin and docs. Full gate PASS. Open: Nasir's check of a real preview.
2026-12-22: a build of main at 74fd93a and the engine 0d1f1fa are installed on the Mac with the magenta previews. Waiting for Nasir to play one of those worlds.
Check in the game (2026-12-22, main session; a debug build of b75bce7 with the engine 0d1f1fa, 1.26.71.1, a separate test data folder on a different Mac from the one with the magenta previews): a new Creative world, played for about two minutes, then Save & Quit. `world_icon.jpeg` is 800x450 and 72087 bytes (the magenta ones were 6430), and its PNG shows the grass and water that were on screen. The game's world list shows the same picture. Closed. The two worlds with magenta previews get a new picture the next time each is played.
