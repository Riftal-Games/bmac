---
id: T-111
title: Import a .mcpack into the pack folder its manifest names
milestone: M5
area: backend
status: done
depends_on: [T-110, T-104]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-cli/tests/content.rs
  - crates/launcher-cli/src/main.rs
  - src-tauri/src/ipc.rs
  - src-tauri/src/ipc/tests.rs
---

## Goal
`bmac content import` takes a `.mcpack` too, placing it in `resource_packs/` or `behavior_packs/` according to its
manifest's modules.

## Acceptance
- [x] A `.mcpack` whose `manifest.json` is at the root, or inside one top folder, is routed by `modules[].type`: any of
      `data`, `script`, `javascript` or `client_data` to `behavior_packs/`, else `resources` to `resource_packs/`.
      `skin_pack`, `world_template`, or no known module is `Unsupported`. Tests.
- [x] The pack's folder is named after `header.uuid`, which must be a UUID in text form (else `NotContent`). A pack of
      that kind with the same uuid, in any folder, is replaced, and a kill or an error at any point leaves the old
      pack or the new one in place, never neither. No `.import-*` folder outlives the next import. Tests.
- [x] Same `Playing` rule, temp-folder and all-or-nothing behaviour as T-110. Tests.
- [x] CLI test: importing a fixture resource pack and a fixture behaviour pack prints `resource_pack` and
      `behavior_pack` lines, and `bmac content packs` lists both.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- `.mcaddon` (T-112). Turning a pack on for any world: the player does that in the game. Development pack folders.

## Context
- Manifest parsing is T-104's `content/manifest.rs`; add `modules` there.
- Replacing on the same uuid: the newest import wins, whatever its version, since the player chose that file.
- Not verified on this Mac: that 1.26.71.1 under bmac-core lists a pack placed in `games/com.mojang/resource_packs/`
  (it is where Android's game installs imported packs, and the folder names are in the game library, T-104 Context).
  Nasir's manual check after T-116: import a pack he owns and look for it in the game's Global Resources, and a
  behaviour pack in a new world's Behavior Packs list.

## Log
From T-109: each `.import-*` folder holds an exclusive `flock` while in use, and the next unpack removes any that is not locked. The replaced pack moved out under a `.import-*` name needs that lock too, or another import can delete it before the swap is done.
From T-110: `NotContent` says "not a Minecraft world (.mcworld)"; reword it once packs import. `add_world` is the per-kind step, `root_with(folder, marker)` finds the content's root and can take `manifest.json`, and `fixture::FakeGame` stands in for a running game.
Paths include src-tauri/src/ipc.rs and its tests: it matches every `ContentError` variant, so `Unsupported` needs a `disk` arm there until T-114. main.rs is for the command's help text only.
Replace step reworded during the build: the first text's order (old out, then new in) had a gap where a kill left the player with neither pack.
Builder (82dac37; Opus 5.6): packs are swapped in one atomic rename, or the new one goes in before the old one leaves; imports take turns through a lock on the pack folder. 883 runs with random kills always left a whole pack.
Review (Fable 5.2): FAIL, round 1. The uuid is checked and compared after cleaning, so `"§a<uuid>"` imports and an installed pack with that text is replaced by the plain uuid; and one test is flaky and turned the gate red. The swap held in 300 kill rounds. Accepted: a power cut just after an import can leave the new pack incomplete with the old one gone.
Round 1 (76a56f2): the uuid is checked and compared as written, ignoring ASCII case. The old flaky test was seeing the deletion of the swapped-out folder, not a gap; its replacement watches the exchange alone. A re-import keeps its numbered folder.
Review (Fable 5.2): PASS on 76a56f2. Kill probes: 450 rounds, 279 killed mid-import, always one whole pack and the other pack untouched. The pack tests passed 40 of 40 under load, and making the exchange two renames failed the new test 5 of 5. Waits for T-123 to merge.
48a9283 Merged. Full gate PASS.
