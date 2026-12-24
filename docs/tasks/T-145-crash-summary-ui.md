---
id: T-145
title: Say why the game crashed in the profile header
milestone: M5
area: ui
status: later
depends_on: [T-144]
e2e: true
paths:
  - ui/src/ipc/game.ts
  - ui/src/ipc/game.test.ts
  - ui/src/game/**
  - ui/src/library/profileText.ts
  - ui/src/library/profileText.test.ts
  - ui/src/library/ProfilePane.tsx
  - ui/src/library/Play.test.tsx
---

## Goal
After a crash the profile header shows ADR-019's line for its cause, with the log still behind Details.

## Acceptance
- [ ] Each cause has its line, checked by the type so a new cause without one does not compile. An unknown cause, and
      a name the UI does not know, keep "The game closed unexpectedly". Tests.
- [ ] The line is one sentence, wraps in the smallest window, and is announced once by the screen reader's live
      region. Tests.
- [ ] Details still opens the raw log, and the line goes away on the next Play. Tests.
- [ ] E2E: the stand-in client prints one known crash text, and the app shows that cause's line.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Buttons that repair something. A list of past crashes. Copying or sending the log.

## Context
- `gameEndLines` in profileText.ts; the notice in ui/src/game/useGameSession.ts. e2e/specs/play.e2e.ts covers today's
  line with the crashing stand-in.

## Log

Set aside (Nasir, 2026-12-24): the crash line stays as it is for now (ADR-019).
