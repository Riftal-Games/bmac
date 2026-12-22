---
id: T-118
title: Drive content import end to end with the stand-in setup
milestone: M5
area: infra
status: done
depends_on: [T-117]
e2e: true
paths:
  - e2e/specs/**
  - e2e/wdio.conf.ts
---

## Goal
One E2E spec imports a tiny fixture world and a tiny fixture pack through the Import button, sees them listed, and
deletes one, against the same app run the other specs use.

## Acceptance
- [x] wdio.conf.ts sets the app's `BMAC_PICK_FILES` to a file in a temp folder it creates and removes (as it does for
      the launch sources), and runs a new `e2e/specs/content.e2e.ts` after play and before library in its explicit
      spec order.
- [x] The spec builds its fixtures at run time in a temp folder with `/usr/bin/zip`: a `.mcworld` (`levelname.txt`
      "E2E World", a few bytes of `level.dat`) and a `.mcpack` resource pack (a `manifest.json` named "E2E Pack" with a
      fresh uuid, and a 1x1 `pack_icon.png` written from a base64 constant). Nothing is added to the repo but the spec.
- [x] With "Default" selected it imports the world: the Worlds tab lists "E2E World" and
      `profile-data/<id>/games/com.mojang/minecraftWorlds/*/levelname.txt` holds it. It imports the pack: the tab
      switches to Resource packs, which lists "E2E Pack" with an icon image whose `naturalWidth` is 1.
- [x] With the stand-in game playing for "Default" (Play, with the game client link pointed at fake_game), Import is
      off and pressing it shows "Stop the game to import"; after Stop, it deletes "E2E World" through the row menu and
      the confirm, and the Worlds tab is back to "No worlds yet".
- [x] The spec checks that no request went to another host and that the Keychain is unchanged, as library.e2e.ts does;
      `BMAC_WDIO_PORT=4485 scripts/gate.sh full` passes, and with `BMAC_SCREENSHOTS=1` the screenshots are saved under
      e2e/screenshots (not committed).

## Out of scope
- `.mcaddon` and behaviour packs in E2E (CLI tests cover them, T-112). Drag and drop: WebDriver cannot make a native
  file drop (T-120 is checked by hand). The native open panel itself.

## Context
- wdio.conf.ts: the app's environment is fixed for the whole run, so `BMAC_PICK_FILES` names a file the spec rewrites
  before each Import; the play spec repoints the `BMAC_GAME_CLIENT` link and may leave it at crashing_game, so this
  spec sets it back to fake_game before Play.
- Fixtures must be tiny and made for the tests, never real worlds or packs (CLAUDE.md, hard rule 1).

## Log
- 2026-12-21 Main, from T-103's E2E run: the Worlds list loads on profile select, Retry and game end only; seed
  fixture worlds before the profile is selected, or switch profiles after seeding. A linked profile-data folder is an
  easy way to drive the "Couldn't load worlds" state.
- 2026-12-22 Main: T-116's E2E step writes the import half of content.e2e.ts and the `BMAC_PICK_FILES` set-up in
  wdio.conf.ts, by this task's Acceptance. This task then adds the delete steps and checks the rest.
From T-117: delete an item whose id also exists in a second profile, and check on disk that the second profile's copy stays. The driver's Enter and Tab don't activate the dialog's buttons, so click them.
Done with T-116 (import) and T-117 (delete, 72a51ec); there was no branch of its own. The full gate that merged T-117 passed, on port 4475. The spec also covers more than asked: two worlds with one name, a second profile with the same ids, a failed delete, and Delete during an import.
