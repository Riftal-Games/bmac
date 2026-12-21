---
id: T-100
title: Save real world previews instead of solid magenta
milestone: M1
area: core
status: todo
depends_on: []
e2e: false
paths:
  - (bmac-core repo; set when the cause is known)
---

## Goal
The world list in the game shows each world's preview picture, not a magenta tile.

## Acceptance
- [ ] The cause is found and written in docs/upstream/ (which call produces the preview, and why it comes out magenta
      on ANGLE over MoltenVK).
- [ ] After playing a world for a minute on 1.26.71.1, its `world_icon.jpeg` shows the world, and the game's world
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
