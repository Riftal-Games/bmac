---
id: T-032
title: Lay out the developer screen as concept A's sidebar beside a main pane
milestone: M3b
area: ui
status: done
depends_on: []
e2e: true
paths:
  - ui/src/App.tsx
  - ui/src/App.test.tsx
  - ui/src/library/**
  - ui/src/styles/**
  - ui/src/WindowFooter.tsx
  - ui/src/useAppVersion.ts
  - e2e/specs/app-version.e2e.ts
---

## Goal
The developer build opens in concept A's frame: a sidebar of places beside a main pane that shows the selected one.
For now the places are "Get the game" (today's screen, kept until the profile header can download, T-041) and
Settings; the sidebar's bottom corner holds an empty account slot that T-034 fills.

## Acceptance
- [x] Tests: in developer mode a `nav` labelled "Library" holds a "Get the game" button (selected at start,
      `aria-current="page"`) and, pinned to the bottom, a "Settings" button above the account slot; pressing Settings
      shows a main pane with the heading "Settings" and nothing else, and moves `aria-current`. With `devMode` false
      the Welcome screen shows and no sidebar renders.
- [x] tokens.css takes the mockups' palette and sizes (background, raised, surface, border, text, muted, accent
      `#4ADE80` and its ink, sidebar width 232 px, controls at least 44 px high); components use tokens only:
      `git grep -nE "#[0-9A-Fa-f]{6}" -- 'ui/src/*.tsx'` prints nothing.
- [x] Sidebar buttons are reachable with Tab and show the focus ring; reduced motion is respected (MotionConfig).
- [x] `BMAC_WDIO_PORT=4465 scripts/gate.sh full` passes with the E2E specs unchanged (Get the game still drives the
      download).
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Profiles in the sidebar (T-038), the account menu (T-034), any Settings content. The window footer with the app
  version stays as it is (the app-version spec reads it).
- A custom title bar: the mockups' traffic lights are the native window's.

## Context
- ADR-008; mockups docs/design/concept-a/A1-ProfileHome.html (layout, spacing, colours). The data in them is made up.
- Developer-only as today: the frame replaces GetTheGame's page behind `__BMAC_DEV__` (lazy import, so the release
  bundle has no library chunk); release builds keep Welcome until ADR-005 is decided.
- GetTheGame renders inside the main pane unchanged; it keeps its own h1.
- Copy rule for all M3b UI tasks: say only what the player acts on. No paths, folders, reassurance, or status rows for
  things that are fine (T-030's rule, ADR-008).
- Runs in parallel with T-031 (no shared paths).

## Log
- 2026-12-18 Nasir: no window footer; the app version moves into the Settings pane. Main session added WindowFooter.tsx, useAppVersion.ts and the app-version E2E spec to paths.
- 2026-12-18 ui-builder: 232 px sidebar (Get the game, Settings pinned low, empty account slot taking an `account`
  prop) beside a main pane; Get the game stays mounted (hidden) under Settings so a download keeps its progress;
  Settings shows "bmac <version>" with loading and Retry states; footer deleted; mockup palette in tokens; the
  app-version spec opens Settings and returns to Get the game for the next spec file.
- 2026-12-18 reviewer: PASS, no required fixes. Notes: release builds show no app version anywhere until Settings
  ships outside developer builds; the focus-ring test checks a class only; unused palette tokens wait for T-034/T-038.
  The acceptance grep above is corrected (the original was malformed). Out of scope's "footer stays" is superseded
  by the Log entry.
- 2026-12-18 merged as db0dcaa via task-finish (full gate with E2E PASS).
