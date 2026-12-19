---
id: T-064
title: Add typed UI wrappers for the game commands
milestone: M1
area: ui
status: done
depends_on: [T-063]
e2e: false
paths:
  - ui/src/ipc/game.ts
  - ui/src/ipc/game.test.ts
---

## Goal
Components reach `game_check`, `game_launch` and `game_stop` only through typed wrappers in ui/src/ipc/. The wrappers
pass on nothing but the contract's fields.

## Acceptance
- [ ] `gameCheck(profileId)` returns a `GameState` union: `ready`, `no_version`, `not_installed`, `no_recipe`,
      `engine_missing`, `files_missing`, `files_wrong`, or `{state: "playing", profileId}`. It is built fresh from
      the known fields, and anything else rejects with `unknown`. Tests.
- [ ] `gameLaunch(profileId, onEvent)` turns the channel's messages into `started`, `log {lines: string[]}` or
      `exited {outcome}`. Malformed messages are dropped, never passed on. `gameStop()` returns a boolean. Tests check
      the command and argument names against the backend's.
- [ ] Rejections are a fixed `GameErrorKind` list (the new kinds, `unknown_profile`, `disk`, `forbidden`), or
      `unknown` for anything else. The backend's own text is never passed on. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Hooks and components (T-065, T-066).

## Context
- Follow ui/src/ipc/profiles.ts and the download channel in ui/src/ipc/versions.ts.
- Contract: T-062 and T-063 as merged. Read src-tauri/src/game.rs for the exact JSON.

## Log

## Result
Merged (2026-12-19), full gate PASS. `ui/src/ipc/game.ts`: `gameCheck`, `gameLaunch(profileId, onEvent)` over a
Channel, `gameStop()`. States, events and outcomes are rebuilt strictly; malformed events are dropped. Error kinds:
no_version, not_installed, no_recipe, engine_missing, files_missing, files_wrong, playing, unknown_profile, disk,
forbidden, unusable; anything else (including `internal`) is `unknown`. Tests cross-check command arguments, serde
tags and variants against src-tauri/src/game.rs. `gameStop` resolves only after the stop (up to 10 s): T-065 shows
Stopping meanwhile.
