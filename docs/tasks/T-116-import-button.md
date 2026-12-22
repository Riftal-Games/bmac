---
id: T-116
title: Import files from an Import button beside the content tabs
milestone: M5
area: ui
status: done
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
- [x] `contentImport(profileId): Promise<ImportResult | null>` with `ImportResult = { added: {kind, id, name}[];
      failures: ContentErrorKind[] }`, built fresh; kinds as T-114's. Tests.
- [x] Import sits at the right end of the tab row (mockups A1, A3), one button for all three tabs. While it works it
      shows a spinner and is off; afterwards the lists reload and the tab switches to the kind of the first added item
      (Add-ons when a behaviour pack came in). A cancel changes nothing. Tests.
- [x] While the selected profile's game runs, Import is `aria-disabled` and pressing it shows "Stop the game to import"
      instead of opening the panel. Tests.
- [x] A failure shows one line under the tabs for the first failed kind: `not_content` "That file isn't a world or
      pack", `unsupported_content` "Only worlds, add-ons and resource packs can be imported", `too_large` "That file
      is too large", `no_space` "Not enough disk space", `playing` "Stop the game to import", anything else "Couldn't
      import that file". Added items still show. Tests.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Drag and drop (T-120). Showing file names or paths.

## Context
- Copy (ADR-008, Nasir): only what the player acts on; no reassurance, no paths.
- `playingProfile(game.session)` gives whose game runs; Library.tsx passes it down today to the sidebar.
- After this merges, ask Nasir for the manual check in T-111's Context.

## Log
Started before T-114 merged; its reviewed command is `content_import({profileId})`, and its E2E waits for T-114 on main. The button must stay off while an import runs, tab switches and profile changes included: a second call waits behind the first with no window to show for it.
Builder (67649fa; Sonnet 5.6): a `useImport` hook owned by Library keeps the button off across tab, profile and Settings changes and drops a result for a profile no longer selected. Any behaviour pack among the added items opens Add-ons; otherwise the first item decides. The chosen tab now survives a visit to Settings. To add once T-114 is on main: the check of the command and its kinds against the Rust source in ipc/content.test.ts. google-download.e2e.ts failed once in four runs ("Other files" label not seen; the mock download can finish first).
Review (Opus 5.6) of 67649fa: FAIL, round 1. A failure that lands while another profile is selected was never shown. It must be kept under its own profile and shown when that profile is selected. Everything else held: copy, one import at a time, focus, the match with T-114's command. The tab surviving a Settings visit is accepted.
Second build (e089e43): failures are kept by profile id and shown only for the selected profile; rebased onto T-114, with the check of `content_import` against the Rust source. A deleted profile's entry stays in memory unseen until bmac quits, since ids are never reused. The download test failed once more; T-126.
Second review (Opus 5.6) of e089e43: PASS; 27 of 29 mutations caught, one test added for the rest that matters. The button was run against the real command with a list of made-up files: a world, an add-on and a bad file together, a cancel, and a stand-in game running. Accepted: if a file is refused because the game runs and the game ends before the import answers, the line stays until the next import.
E2E (86f5b89; Sonnet 5.6): PASS, 11 of 11 in three full runs; one of those runs failed on the download label (T-126). The new content.e2e.ts imports a world and a pack, refuses a file that is neither, cancels, and tries Import with the stand-in game running. The main session read the spec and looked at the screenshots.
6829de9 Merged. Full gate PASS with the new content spec in it.
