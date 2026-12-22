---
id: T-121
title: Pass stack arguments correctly in the other GL calls the game imports
milestone: M1
area: core
status: done
depends_on: [T-100]
e2e: false
paths:
  - (mcpelauncher-client repo) src/fake_egl.cpp
  - (bmac-core repo) the mcpelauncher-client pin, README.md
  - core.lock
  - docs/upstream/**
---

## Goal
Every GL call the game imports whose arguments spill onto the stack reaches ANGLE with the values the game passed.

## Acceptance
- [x] docs/upstream/ lists the GL functions 1.26.71.1 imports that have more than 8 integer or pointer arguments, and
      which of them the Android and Apple arm64 layouts read differently.
- [x] Each one that differs has a wrapper beside T-100's. A probe calling it with the Android layout gives the right
      pixels, with garbage in the upper halves of the slots.
- [x] The smoke launch passes on 1.26.71.1, and `scripts/gate.sh fast` passes.

## Out of scope
- `glCopyImageSubDataEXT` (T-100). Libraries other than GL.

## Context
- Found by T-100's probe: `glBlitFramebuffer` and `glTexSubImage3D` fail with GL error 0x500 when called with the
  Android layout and work with Apple's. `glCompressedTexSubImage3D` has the same shape and is untested. The game
  looks up `glTexSubImage3D`, `glCompressedTexSubImage3D` and `glBlitFramebufferANGLE` by name at run time.
- No visible fault is linked to these yet; texture uploads to 3D or array textures are the likely place.

## Log
Builder (Opus 5.6; client 3d102f0, core 0f6d546, launcher 1a9cdf6): one template makes the wrappers for the blit, 3D texture update and image copy names, T-100's included. Of the functions 1.26.71.1 reaches, 13 have more than 8 integer or pointer arguments and 6 of those read differently (docs/upstream/gl-stack-arguments.md). Pixel probe with garbage in the slots' upper halves: 18 of 32 failed before, 0 after. Smoke launch on 1.26.71.1 PASS, without a screenshot. Gate fast PASS.
Review (Fable 5.2): PASS, with its own library survey and probes: 30 of 56 pixel cases failed before, 0 after, also with the object the pinned build shipped; all six deliberate breaks were noticed. Notes: no committed test guards the wrappers; the client's own code must not call the wrapped functions through glad, and does not. Not known: which textures the game updates through these calls. Client `bmac` and core `ng` fast-forwarded.
a86e07c Merged. Full gate PASS; its smoke launch was skipped (`BMAC_SMOKE_PROFILE` not set), so the main session ran `scripts/smoke-launch.sh` on main afterwards with a test data folder: PASS on 1.26.71.1.
