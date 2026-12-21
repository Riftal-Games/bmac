---
id: T-046
title: Show Worlds, Add-ons and Resource packs tabs with an empty state
milestone: M3b
area: ui
status: done
depends_on: [T-045]
e2e: false
paths:
  - ui/src/library/**
---

## Goal
Under the profile header sit the three content tabs of concept A, each showing only an empty state for now.

## Acceptance
- [ ] Radix Tabs with a tab list labelled "Profile content": Worlds (selected at start), Add-ons, Resource packs;
      arrow keys move between tabs. Test.
- [ ] Each panel says one line: "No worlds yet", "No add-ons yet", "No resource packs yet". No Import button and no
      search field, since neither can do anything yet. Test.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Reading, importing, backing up or removing any content. That needs a data folder per profile (`-dd`, see
  docs/upstream/client-cli.md, "The data folder": worlds live in `games/com.mojang/minecraftWorlds/`) and a check of
  what mcpelauncher-client supports (ADR-008, Consequences). It belongs with M2's per-profile folders.

## Context
- Mockups A1 (Worlds list), A2 ("No worlds yet"), A3 (Add-ons). The tabs share one list pattern later; here only
  the empty state is built.

## Log
- 2026-12-21 Builder: ContentTabs.tsx with Tabs from the unified radix-ui package (no new dependency), one empty line
  per panel above a decorative icon tile, and an outline while profiles load or fail. The chosen tab stays across
  profiles. The selected-tab pill moves only when the tab changes, so the download card no longer leaves it behind
  (found in an E2E screenshot). 5 tests.
- 2026-12-21 Review PASS, no fixes. Nits for later: each panel is a tab stop (set tabIndex -1 once panels hold rows);
  the shared tab state will need a look when content is per profile.
- 2026-12-21 Merged as 16ced75 (full gate PASS, 3 spec files). 432 UI tests.
