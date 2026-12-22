---
id: T-121
title: Pass stack arguments correctly in the other GL calls the game imports
milestone: M1
area: core
status: in_progress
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
- [ ] docs/upstream/ lists the GL functions 1.26.71.1 imports that have more than 8 integer or pointer arguments, and
      which of them the Android and Apple arm64 layouts read differently.
- [ ] Each one that differs has a wrapper beside T-100's. A probe calling it with the Android layout gives the right
      pixels, with garbage in the upper halves of the slots.
- [ ] The smoke launch passes on 1.26.71.1, and `scripts/gate.sh fast` passes.

## Out of scope
- `glCopyImageSubDataEXT` (T-100). Libraries other than GL.

## Context
- Found by T-100's probe: `glBlitFramebuffer` and `glTexSubImage3D` fail with GL error 0x500 when called with the
  Android layout and work with Apple's. `glCompressedTexSubImage3D` has the same shape and is untested. The game
  imports `glTexSubImage3D`, `glCompressedTexSubImage3D` and `glBlitFramebufferANGLE`.
- No visible fault is linked to these yet; texture uploads to 3D or array textures are the likely place.

## Log
