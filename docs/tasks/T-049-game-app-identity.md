---
id: T-049
title: Start the game from a helper app bundle named bmac with bmac's icon
milestone: M1
area: backend
status: done
depends_on: [S-8]
e2e: false
paths:
  - crates/launcher-core/src/gamebundle/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-cli/src/**
---

## Goal
While the game runs, the menu bar, Dock and Cmd+Tab show "bmac" with bmac's icon instead of "mcpelauncher-client".
Nasir flagged it on 2026-12-18 and again on 2026-12-19. The window title and the engine's in-window menu strip are
bmac-core changes and are T-051.

## Acceptance
- [ ] `launcher-core` builds (or refreshes, when the client or icon changed) a helper bundle for a given engine
      build, named "bmac" (CFBundleName, CFBundleDisplayName) with bmac's icon (src-tauri/icons/icon.icns), in
      bmac's data folder, never in the repo. Unit tests cover the Info.plist and the refresh rule.
- [ ] `bmac game-bundle --client <path>` (or a similar CLI command) builds it and prints the path of the executable
      to start; DYLD_LIBRARY_PATH, XDG_* and the client's relative library paths (ANGLE, `../Frameworks/mvk-angle`)
      still work when the client is started from inside the bundle, without /usr/bin/open (SIP strips DYLD_*).
- [ ] With a scratch 1.26.71.1 run started through the bundle, a Deskward screenshot shows "bmac" in the menu bar,
      the standard app menu (Hide, Quit with Cmd+Q) and bmac's icon in the Dock (main session takes it).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Wiring it into the app's Play button (M1 launch tasks), the window title and the menu strip (T-051).

## Decided
- 2026-12-18 Nasir: the menu bar, Dock and Cmd+Tab show "bmac"; the game window's title shows the profile's name.
  A profile called "Default" would make a poor app name, so the name stays fixed and the profile goes in the title.

## Context
- ADR-001 (S-8): the client is a bare binary started with DYLD_LIBRARY_PATH and XDG_* set; a helper bundle must keep
  those (LSEnvironment, or exec from a small launcher inside the bundle). SIP strips DYLD_* through protected
  binaries, so don't go through /usr/bin/open with them.

## Result
Merged b2a6d59 (2026-12-19). `bmac game-bundle --client <path>` builds a helper `bmac.app` in bmac's data folder
(`game-app.noindex`), with the client linked in at Contents/MacOS/bmac. A 1.26.71.1 run started through it showed
"bmac" in the menu bar and bmac's icon in the Dock (Deskward screenshot). Review passed after five small fixes.
The window title and the engine's menu strip are T-051.
