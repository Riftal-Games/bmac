---
id: T-108
title: List the selected profile's packs in the Add-ons and Resource packs tabs
milestone: M5
area: ui
status: done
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
- [x] `contentPacks(profileId): Promise<Pack[]>`, `Pack = { kind: "resource_pack" | "behavior_pack"; id; name;
      version: string | null; hasIcon }`, built fresh; malformed answers reject with `unknown`. Tests.
- [x] Add-ons shows `behavior_pack` rows, Resource packs shows `resource_pack` rows, in the order given; each row has
      the pack icon (through `contentIcon`, same rules as T-107) or the tab's tile, the name, and the version when
      known. Empty states stay as they are. Tests.
- [x] Both tabs share one load with the Worlds tab's triggers (profile selected, its game ended) and the same loading
      and failure states ("Couldn't load add-ons" / "Couldn't load resource packs" with Retry). Tests.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- The mockup's on/off switch per add-on: the game turns packs on per world, in its own world settings, so bmac has no
  profile-wide switch to drive. The search field. Import and delete (T-116, T-117).

## Context
- Mockup A3 (docs/design/concept-a/A3-AddOns.html): the shared list pattern.
- An add-on made of a behaviour pack and a resource pack shows in both tabs (T-104 Context).

## Log
Paths include the two tests whose mocks refuse unknown commands: they need `content_packs` as they needed `content_worlds` in T-103. From T-107: `contentIcon` takes the item kind, `useWorldIcons.ts` holds the icon rules, and tiles are 64x36 for worlds.
Builder (d5938fa; Sonnet 5.6): `contentPacks`, one shared load and icon hook for worlds and packs, a panel per tab. The mockup's top border on the list is left out: the tab row already has one. ui 575 tests, fast gate PASS.
Review (Opus 5.6): PASS; 19 deliberate breaks each failed a test. Left: every pack icon is asked for when the list loads, even for a tab that isn't open.
E2E (Sonnet 5.6, 4f809b4): PASS, 3 of 3 whole-suite runs, no stall. The main session read the spec and screenshots. Loading, failure and Retry are covered by unit tests only.
Full gate FAIL: the T-123 stall, from the library spec's first test on, before any pack was seeded. Not a round against this task; to be run again.
903cfbc: `showTab` awaits the tab before focusing it. With the click taken out, its three pack tests failed before and passed after; whole suite PASS. Waits for T-123 to merge.
881ccd7 Merged. Full gate PASS, with the new pack tests in the library spec.
