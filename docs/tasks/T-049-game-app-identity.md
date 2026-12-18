---
id: T-049
title: Run the game under bmac's own app name and icon, without the engine's debug menu
milestone: M1
area: core
status: todo
depends_on: [S-8]
e2e: false
paths:
  - (to plan with M1's launch tasks: the helper bundle is built by the launch code; the menu change is a bmac-core patch)
---

## Goal
While the game runs, macOS shows bmac's chosen app name and icon in the menu bar, Dock and Cmd+Tab, and the game
window has no engine debug strip. Nasir flagged both on 2026-12-18: the menu bar read "mcpelauncher-client" with
only "Window", and the game window shows the engine's "File Mods View Video Help" strip.

## Acceptance (draft, refine when M1 is planned)
- [ ] The game starts from a helper app bundle named "bmac" (CFBundleName/CFBundleDisplayName) with bmac's icon;
      the menu bar shows "bmac", with the standard app menu (Hide, Quit with Cmd+Q) and Window menu.
- [ ] The game window's title is the profile's name (set at launch; a rename applies at the next launch).
- [ ] The engine's in-window menu strip is hidden in release builds (bmac-core patch, recorded in core.lock);
      developer builds may keep it behind a flag.
- [ ] Screenshot of the menu bar and game window while running (Deskward).

## Decided
- 2026-12-18 Nasir: the menu bar, Dock and Cmd+Tab show "bmac"; the game window's title shows the profile's name.
  A profile called "Default" would make a poor app name, so the name stays fixed and the profile goes in the title.

## Context
- ADR-001 (S-8): the client is a bare binary started with DYLD_LIBRARY_PATH and XDG_* set; a helper bundle must keep
  those (LSEnvironment, or exec from a small launcher inside the bundle). SIP strips DYLD_* through protected
  binaries, so don't go through /usr/bin/open with them.
