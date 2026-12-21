---
id: T-116
title: Import files from an Import button beside the content tabs
milestone: M5
area: ui
status: todo
depends_on: [T-108, T-114]
e2e: true
paths:
  - ui/src/ipc/content.ts
  - ui/src/ipc/content.test.ts
  - ui/src/library/**
---

## Goal
An Import button beside the content tabs opens the file panel, and what the player picked appears in the right tab.

## Acceptance
- [ ] `contentImport(profileId): Promise<ImportResult | null>` with `ImportResult = { added: {kind, id, name}[];
      failures: ContentErrorKind[] }`, built fresh; kinds as T-114's. Tests.
- [ ] Import sits at the right end of the tab row (mockups A1, A3), one button for all three tabs. While it works it
      shows a spinner and is off; afterwards the lists reload and the tab switches to the kind of the first added item
      (Add-ons when a behaviour pack came in). A cancel changes nothing. Tests.
- [ ] While the selected profile's game runs, Import is `aria-disabled` and pressing it shows "Stop the game to import"
      instead of opening the panel. Tests.
- [ ] A failure shows one line under the tabs for the first failed kind: `not_content` "That file isn't a world or
      pack", `unsupported_content` "Only worlds, add-ons and resource packs can be imported", `too_large` "That file
      is too large", `no_space` "Not enough disk space", `playing` "Stop the game to import", anything else "Couldn't
      import that file". Added items still show. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Drag and drop (T-120). Showing file names or paths.

## Context
- Copy (ADR-008, Nasir): only what the player acts on; no reassurance, no paths.
- `playingProfile(game.session)` gives whose game runs; Library.tsx passes it down today to the sidebar.
- After this merges, ask Nasir for the manual check in T-111's Context.

## Log
