---
id: T-107
title: Show each world's preview image in the Worlds list
milestone: M5
area: ui
status: done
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
- [x] `contentIcon(profileId, kind, id): Promise<string | null>` accepts only a string starting with
      `data:image/jpeg;base64,` or `data:image/png;base64,`, else rejects with `unknown`. Tests.
- [x] A row whose world has `hasIcon` asks for its icon once per list load and shows it as a 16:9 image with an empty
      `alt` (the name is beside it); with no icon, a null answer, a failure or an image that fails to decode it keeps
      the world tile. Rows render before any icon arrives. Tests.
- [x] Switching profile drops icons the old profile's requests return late. Test.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Pack icons (T-108). Any workaround for the solid magenta previews: the game writes them so today (T-100), and the
  row shows what the file holds.

## Context
- Mockup A1 for the thumbnail's size and corner radius.

## Log
From T-106: `content_icon` has not been called from a running window yet, so the E2E check must show a real icon arriving through it. `contentKinds` in ui/src/ipc/content.ts lacks `unknown_item`; add it here.
Builder (e407b40; Opus 5.6): `contentIcon`, `useWorldIcons`, previews over the world tile, now 64x36. ui 554 tests, fast gate PASS.
Review (Fable 5.2): PASS; nine deliberate breaks each failed a test. Left: the "null answer or a failure" test is weaker than its name (the "game ends" test covers it), and icons of worlds that left the list are not pruned within a profile.
E2E (Sonnet 5.6, a3a13d6): three tests in library.e2e.ts show a JPEG and a PNG arriving through `content_icon`, and the tile for a broken or missing icon. Reported FAIL for one stalled run in 10. The main session read the spec and screenshots and does not hold T-107 for it: the stall began in the options menu test, before any world was seeded, on a profile with no worlds. Filed as T-123.
81c7899 Merged. Full gate PASS, with the new previews tests in the library spec.
