---
id: T-103
title: List the selected profile's worlds in the Worlds tab
milestone: M5
area: ui
status: in_progress
depends_on: [T-102]
e2e: true
paths:
  - ui/src/ipc/content.ts
  - ui/src/ipc/content.test.ts
  - ui/src/library/**
  - ui/src/versions/Download.test.tsx
  - ui/src/google/PlayTerms.test.tsx
---

## Goal
The Worlds tab shows the selected profile's worlds, newest played first, each with its name and when it was last
played.

## Acceptance
- [ ] `contentWorlds(profileId): Promise<World[]>` in ui/src/ipc/content.ts, `World = { id: string; name: string;
      lastPlayed: number | null; hasIcon: boolean }`, built fresh from known fields; a malformed answer rejects with
      `unknown`; rejections are a fixed `ContentErrorKind` list or `unknown`, never the backend's text. Tests check the
      command and argument names against src-tauri's.
- [ ] The Worlds panel lists one row per world in the order given: the world tile (the existing `WorldIcon` for now),
      the name, and the last-played text ("Today", "Yesterday", else day and short month, with the year when it is not
      this year; nothing when null). "No worlds yet" stays for an empty list. Tests with a pinned clock and locale.
- [ ] The list loads when a profile is selected and again when that profile's game ends; while it loads the panel shows
      an outline, and a failed load shows one line with Retry. Tests.
- [ ] Panels with rows are not a tab stop of their own (`tabIndex={-1}`, from T-046's review); arrow keys still move
      between tabs. Test.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Previews (T-107), packs (T-108), Import (T-116), Delete (T-117). The mockup's search field, Size, Last backup and
  Back up: no backend for them yet.

## Context
- Mockup A1 (docs/design/concept-a/A1-ProfileHome.html): a table with World and Last played columns; build those two.
- Copy (ADR-008, Nasir): only what the player acts on, no paths. The failure line: "Couldn't load worlds".
- `playingProfile(game.session)` (ui/src/game/gameView.ts) says whose game runs; Library.tsx already uses it.
- Follow ui/src/ipc/profiles.ts and game.ts for the wrapper shape (T-037).

## Log
- 2026-12-21 Main: added ui/src/versions/Download.test.tsx and ui/src/google/PlayTerms.test.tsx to `paths`. Their
  strict backend mocks reject `content_worlds`, which the Worlds panel now calls on every profile; each needs the
  command answered with an empty list, like the library tests' mocks.
