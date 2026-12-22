---
id: T-120
title: Import files dropped onto the window
milestone: M5
area: ui
status: in_progress
depends_on: [T-116, T-119]
e2e: true
paths:
  - ui/src/ipc/content.ts
  - ui/src/ipc/content.test.ts
  - ui/src/library/**
---

## Goal
Dropping `.mcworld`, `.mcpack` or `.mcaddon` files on the window imports them into the selected profile, as Import
does.

## Acceptance
- [ ] `onContentDrag(handler): Promise<unlisten>` wraps Tauri's webview drag-drop event and passes only `"enter" |
      "leave" | "drop"`, never paths or positions; `contentImportDropped(profileId)` as `contentImport`. Tests.
- [ ] While files are dragged over the window, the content area shows a drop outline with "Drop to import"; leave or
      drop removes it. Tests.
- [ ] A drop runs the same flow as Import (T-116): spinner, reload, tab switch, failure lines; while the selected
      profile's game runs it shows "Stop the game to import" and imports nothing. With no profile selected, a drop does
      nothing. Tests.
- [ ] `scripts/gate.sh fast` passes. Manual check by Nasir or the E2E tester with Screen Recording: dragging a fixture
      `.mcworld` from Finder onto the window lists it (WebDriver cannot make a native drop).

## Out of scope
- Dropping onto a sidebar profile to import into that profile.

## Context
- ESLint allows `@tauri-apps/*` only in ui/src/ipc/, so the event listener lives in content.ts.
- Mockups have no drop state; keep it to an outline in the accent colour and one line.

## Log
From T-119: listen with `getCurrentWebviewWindow().onDragDropEvent`. A plain `listen("tauri://drag-drop")` also hears drops on the sign-in window. Tauri puts full paths in the enter and drop events; the UI must not keep or show them.
Nasir's check by hand must include one real drop from Finder: nothing else shows that a drop reaches the backend.
From T-117: a drop can start an import while a delete confirmation is open, which the Import button cannot. Delete must then stay off until the lists have loaded again; test it.
