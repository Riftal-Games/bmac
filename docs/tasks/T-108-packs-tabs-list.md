---
id: T-108
title: List the selected profile's packs in the Add-ons and Resource packs tabs
milestone: M5
area: ui
status: in_progress
depends_on: [T-107]
e2e: true
paths:
  - ui/src/ipc/content.ts
  - ui/src/ipc/content.test.ts
  - ui/src/library/**
  - ui/src/versions/Download.test.tsx
  - ui/src/google/PlayTerms.test.tsx
---

## Goal
Add-ons lists the profile's behaviour packs and Resource packs lists its resource packs, each row with the pack's
icon, name and version.

## Acceptance
- [ ] `contentPacks(profileId): Promise<Pack[]>`, `Pack = { kind: "resource_pack" | "behavior_pack"; id; name;
      version: string | null; hasIcon }`, built fresh; malformed answers reject with `unknown`. Tests.
- [ ] Add-ons shows `behavior_pack` rows, Resource packs shows `resource_pack` rows, in the order given; each row has
      the pack icon (through `contentIcon`, same rules as T-107) or the tab's tile, the name, and the version when
      known. Empty states stay as they are. Tests.
- [ ] Both tabs share one load with the Worlds tab's triggers (profile selected, its game ended) and the same loading
      and failure states ("Couldn't load add-ons" / "Couldn't load resource packs" with Retry). Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The mockup's on/off switch per add-on: the game turns packs on per world, in its own world settings, so bmac has no
  profile-wide switch to drive. The search field. Import and delete (T-116, T-117).

## Context
- Mockup A3 (docs/design/concept-a/A3-AddOns.html): the shared list pattern.
- An add-on made of a behaviour pack and a resource pack shows in both tabs (T-104 Context).

## Log
Paths include the two tests whose mocks refuse unknown commands: they need `content_packs` as they needed `content_worlds` in T-103. From T-107: `contentIcon` takes the item kind, `useWorldIcons.ts` holds the icon rules, and tiles are 64x36 for worlds.
