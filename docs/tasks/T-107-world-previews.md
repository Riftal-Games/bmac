---
id: T-107
title: Show each world's preview image in the Worlds list
milestone: M5
area: ui
status: in_progress
depends_on: [T-103, T-106]
e2e: true
paths:
  - ui/src/ipc/content.ts
  - ui/src/ipc/content.test.ts
  - ui/src/library/**
---

## Goal
A world row shows the world's own preview image where it has one, and the world tile where it has none.

## Acceptance
- [ ] `contentIcon(profileId, kind, id): Promise<string | null>` accepts only a string starting with
      `data:image/jpeg;base64,` or `data:image/png;base64,`, else rejects with `unknown`. Tests.
- [ ] A row whose world has `hasIcon` asks for its icon once per list load and shows it as a 16:9 image with an empty
      `alt` (the name is beside it); with no icon, a null answer, a failure or an image that fails to decode it keeps
      the world tile. Rows render before any icon arrives. Tests.
- [ ] Switching profile drops icons the old profile's requests return late. Test.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Pack icons (T-108). Any workaround for the solid magenta previews: the game writes them so today (T-100), and the
  row shows what the file holds.

## Context
- Mockup A1 for the thumbnail's size and corner radius.

## Log
From T-106: `content_icon` has not been called from a running window yet, so the E2E check must show a real icon arriving through it. `contentKinds` in ui/src/ipc/content.ts lacks `unknown_item`; add it here.
