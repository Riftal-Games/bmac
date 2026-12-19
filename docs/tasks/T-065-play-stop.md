---
id: T-065
title: Make Play start the profile's game, with Stop while it runs
milestone: M1
area: ui
status: done
depends_on: [T-040, T-064, T-071]
e2e: false
paths:
  - ui/src/library/**
  - ui/src/game/**
  - ui/src/App.test.tsx
---

## Goal
Pressing Play on a signed-in profile whose version is installed starts its game. While the game runs, the header's
main action is Stop. When the game ends, it returns to Play.

## Acceptance
- [ ] Play is enabled when T-040's rules allow it and `gameCheck` is `ready`. Otherwise it stays T-040's greyed
      Play, with the tooltip reason: `no_recipe` gives "This version can't be played yet". `engine_missing`,
      `files_missing` and `files_wrong` give "Playing isn't available yet". Another profile `playing` gives
      "Minecraft is already running". Tests for each.
- [ ] Clicking Play calls `gameLaunch` once. The button is busy until `started`, then the action is "Stop", which
      calls `gameStop`. On `exited` the action returns to Play, and the check runs again. The sidebar line of the
      playing profile reads "<version> · Playing". Tests.
- [ ] `exited` with `crashed` shows one line, "The game closed unexpectedly". `incompatible` shows "This version
      can't be played on this Mac". `quit` and `stopped` show nothing. Tests.
- [ ] One game session lives in the frame, not the header: switching profiles or places never calls `gameStop`. On
      mount, a `playing` answer restores Stop on that profile. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The log view (T-066). E2E (T-068). Hiding or closing the launcher while playing, and a start deadline: not decided.

## Context
- T-040 must be merged first. It draws Play greyed with the "Playing isn't available yet" tooltip (Radix Tooltip,
  `aria-disabled`, focusable) and the Download and Sign-in-to-play states. Build on that button. Do not add a second
  one.
- Copy rules (ADR-008 and the UI-copy note): only what the player acts on. No paths, no reassurance, and no
  technical words such as engine, recipe, PlayFab or log on the main screen. The strings above are proposals, so
  keep them in profileText.ts, where Nasir can change them in one place.
- Like `useDownload`, the session hook belongs in the frame (Library.tsx), because a component unmounting must not end
  the game.

## Log

## Result
Merged (2026-12-19), full gate PASS. Play starts the profile's game when T-040 allows it and `gameCheck` is ready;
otherwise greyed with the reason (no_recipe "This version can't be played yet"; engine/files "Playing isn't available
yet"; another profile "Minecraft is already running"; Play is aria-busy during the first check). While it runs the
action is Stop, then "Stopping" (busy) until `gameStop` resolves. Sidebar "<version> · Playing" with a dot. Crash and
incompatible lines; quit/stopped show nothing. The session lives in Library.tsx; a `playing` answer on mount restores
Stop and polls `gameCheck` every 2 s (skipping a tick while one is in flight). Extra strings in profileText.ts:
"Couldn't start the game. Try again.", "This profile no longer exists. Choose another profile.", "Couldn't stop the
game. Try again." Not yet run in the real app (T-068).
- 2026-12-19 Live check by the main session in the dev app: Survival (1.26.71.1) Play started the game (Minecraft menu, window "Survival"); the header showed Stop and the sidebar "1.26.71.1 · Playing"; Stop ended it and the action returned to Play.
