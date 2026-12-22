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
- [x] `onContentDrag(handler): Promise<unlisten>` wraps Tauri's webview drag-drop event and passes only `"enter" |
      "leave" | "drop"`, never paths or positions; `contentImportDropped(profileId)` as `contentImport`. Tests.
- [x] While files are dragged over the window, the content area shows a drop outline with "Drop to import"; leave or
      drop removes it. Tests.
- [x] A drop runs the same flow as Import (T-116): spinner, reload, tab switch, failure lines; while the selected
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
Builder (4b73ae9; Sonnet 5.6): a drop and the Import button run the same function. Gate fast PASS (728 UI tests), all five E2E specs pass. In the running app, drag events sent by the page showed and removed the outline; no real drag was tried. wry sends no leave when a drag ends without an exit or a drop, so a pointer move or press in the page also removes the outline. Decided by the main session: an open modal blocks drops, and there is no outline while the profile's game runs (a drop then still says to stop it).
Builder's changes (e51c23b): any open dialog in the page blocks drops, found by its role, so one added later counts too; no outline while the game runs or stops. Gate fast PASS (738 UI tests), all five E2E specs pass. In review.
Review (Opus 5.6): PASS; 26 of 31 single code changes were caught, and three test gaps go back to the builder. In the running app, with drag events sent by the page: no path reached the page or the log, the new wrapper element moved nothing at 1100x720 or 800x520, drops worked again after dialogs were opened and closed quickly, and Import and Delete worked as before. No E2E run of its own: WebDriver cannot make a native drop.
Nasir's check by hand: drop a world from Finder; first hold it still over the window for a few seconds and move it around, since any pointer move the page hears hides the outline and nobody has seen whether a real drag sends one; drag out of the window; press Escape during a drag.
Test changes (ab1206a): the three gaps are closed, and the dialog observer's disconnect has a test. Each new test was seen to fail with the code broken. Gate fast PASS (739 UI tests); no app code changed.
737397b Merged. Full gate PASS. Stays in progress until Nasir has dropped a real file from Finder.
Checked by the main session on 2026-12-22 in a debug build of b75bce7 with a separate test data folder: the Import button's real macOS file window opens, greys out a PDF, does nothing on Cancel, and imports a world and a pack picked together; the pack shows in the game under Settings > Global Resources > My Packs; deleting the world from its row's menu removed it from the list and the disk and left the pack. The drop from Finder was not tried: the screen-control tool refuses drags out of Finder. It is still Nasir's.
