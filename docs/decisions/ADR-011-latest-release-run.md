# ADR-011: Running the latest release to the start screen

Status: proposed (positive-but-partial result; decisions for Nasir below)
Date: 2026-12-18
Spike: S-11 (docs/tasks/S-11-latest-release-run.md), following ADR-010 / S-10

## Context

Nasir, 2026-12-18 (voice): running the latest release is the top priority, "do anything you need to do". ADR-010
left 1.26.71.1 downloaded but unstartable: a macOS-arm64 linker bug plus Google Play's PairIP protection on three
of its libraries. S-11 carried ADR-010's route C through: the linker fix and submodule pins already prepared
(follow-ups 1 and 2), the compatibility mod built from its public source with its Google Play part compiled out,
Microsoft's public PlayFab release in place of the game's wrapped copy, and an older game version's `libmaesdk.so`
in place of the game's wrapped copy. Measurements, logs and the exact libraries are in
[docs/upstream/latest-release-run.md](../upstream/latest-release-run.md).

Result: **1.26.71.1 starts, renders at OpenGL ES 3.1 on ANGLE/Vulkan/MoltenVK, and reaches its first-run start
screen** — the first time any 1.26.x release has shown its UI on this Mac. It does not yet reach a loaded world:
"Play Minecraft" (create first world) raises the game's generic error dialog. The protection was not the blocker
and was not faked or bypassed; the remaining gap is library version-compatibility.

## What works

- **The start-up chain.** With the linker fix, each PairIP-wrapped library's init runs; `libpairipcore`'s
  `ExecuteProgram` is called once per wrapped library with that library's own data and returns success, so the
  protection ran as designed and admitted the libraries. The game then renders ES 3.1 and shows its start screen.
- **PlayFab substitution, if the version is right.** The game's wrapped `libPlayFabMultiplayer.so` exports 98
  symbols (including ten `PFPubSub*`). Public PlayFab 1.9.5 and 1.9.8 match that set exactly; 1.9.0 is missing the
  `PFPubSub*` ten and crashes the game on its first HTTP call. The mod's pinned PlayFab (v1.8.4 in its README,
  v1.9.0 in its Makefile) is therefore too old; 1.9.5+ is required for 1.26.71.1.
- **libmaesdk substitution, with a caveat.** 1.26.71.1's own `libmaesdk.so` leaves 188 imports for PairIP to fill
  and cannot load under the core. An older game's copy whose imports are all declared loads instead; 1.26.0.2's
  does. It is still PairIP-wrapped and its `ExecuteProgram` runs; it is simply the 1.26.0.2 telemetry SDK under the
  1.26.71.1 game.

## What breaks, and with each new release

- **World start fails** under route C as it stands. The one concrete malfunction is the mismatched older
  `libmaesdk.so`: its telemetry SDK cannot open its SQLite store, and world create/start exercises more of that
  mismatched surface. This is not Play Integrity (integrity passed at load; the UI rendered) and not the benign
  "missing native symbol" lines (identical in the working 1.21.72.01).
- **Every new release can move the target three ways at once:** the PairIP page layout (needs the linker fix, now
  prepared), the PlayFab export set (needs a public PlayFab whose symbols match — a per-release check), and the
  `libmaesdk.so` import set (needs an older game whose copy is both fully declared and new enough to fit). The
  third is the hard one: the only unwrapped-enough `libmaesdk.so` is from an older game, and "old enough to load,
  new enough to work" may be a narrow or empty window per release.

## Changes needed, as task-sized items

In bmac-core (none committed in this spike; all are carried forward from ADR-010 or new here):

1. **Linker page-rounding fix** — ADR-010 follow-up 1, unchanged. Confirmed load-bearing for 1.26.x: without it the
   wrapped init segments are non-executable.
2. **Submodule pin bump** — ADR-010 follow-up 2, unchanged (core `5ef097d`, libc-shim `72cb73d`, client `61d957e`).
3. **A supported-but-degraded path is not enough for M1.** The core reaches the start screen but not a world, so
   bmac must not yet advertise 1.26.71.1 as runnable. Keep `compat.rs` and the version list as ADR-010 follow-up 7
   says.
4. Host FMOD (ADR-010 follow-up 4) is **not** required to start 1.26.71.1; the Android-FMOD fallback works. Leave
   it as a quality item.

In bmac (all blocked on Nasir's terms answer below; none started):

5. **Fetch Microsoft's public PlayFab at setup, version-checked per release.** A bmac setup/launch step would need
   to place a PlayFab `.so` whose export set matches the installed game's wrapped copy (1.9.5+ for 1.26.71.1),
   by hash, MIT-licensed, to the user's machine only. A per-release symbol check belongs here, because the wrong
   version crashes silently.
6. **Obtain a compatible `libmaesdk.so`.** The only known source is an older game version bmac downloads with the
   user's account; it is a game file and stays on the user's machine (hard rule 1). Which older version fits which
   release has to be found per release and is not guaranteed to exist. This is the route's weakest point.
7. **Build the compatibility mod from source, Google Play part off.** bmac would need to build (or vendor a build
   recipe for) `libmcpelauncher-updates.so` from its public source with validation and the PairIP JNI bridge
   compiled out, widen its version window, and place it plus `patches/` in the data folder's `mods/`. No prebuilt
   mod binary is ever run (S-11 rule).
8. **Decide the mod's library-swap mechanics.** The mod copies substitute `.so` files into the game folder; bmac's
   game folders are meant to be the extracted download. Decide whether to compose a separate run folder (as S-11
   did, with a symlinked `libmaesdk.so`) or let the mod write into the version folder.

## Terms, for ADR-005, in plain words

Route C makes a Play-protected game run by replacing two of its libraries with other builds, not by defeating the
protection — `libpairipcore` runs as designed and admits the libraries. The questions this raises are Nasir's under
ADR-005, not engineering calls:

- **The game and its files stay the user's own.** Every game file (both 1.26.71.1 and the older 1.26.0.2 whose
  `libmaesdk.so` is borrowed) comes from the user's own licensed Google Play download with the user's account.
  bmac ships none of them (hard rule 1); they live only on the user's machine. ADR-005 section D already records
  that the game's own terms forbid redistributing game files and require downloads from an authorised source —
  both still hold here, because nothing is redistributed and the source is Google Play.
- **Mixing versions.** Route C runs one release's game against another release's `libmaesdk.so`, both the user's
  own. Whether running the game with an older copy of one of its own libraries, swapped in by a tool, is within
  the Minecraft EULA and the Google Play terms for a user who owns the game is a terms question, not something this
  spike can answer. It is sharper than the download question ADR-002 already recorded, because it changes how the
  game runs, not just how it was obtained.
- **The substitute PlayFab is cleanly licensed.** Microsoft's public PlayFab build is MIT; it may be fetched to the
  user's machine and, subject to ADR-005's shipping decision, potentially bundled. It is not a game file.
- **Running the protection as designed vs. around it.** S-11 kept strictly to "replace protected libraries with
  official unprotected ones, or let the protection run" and never faked a result. If a future release's
  `libmaesdk.so` has no workable older substitute, the only remaining route would be D (making PairIP's program run
  some other way), which is the sharpest terms question of all and was deliberately not entered.

## Decision

Recommended, for Nasir to confirm or change:

1. **Do not advertise 1.26.71.1 as runnable yet.** It renders but has no loaded world; `compat.rs` and the version
   list stay as ADR-010 says until a world loads.
2. **The protection route is viable as far as the UI, and stays source-only.** The linker fix and pins (follow-ups
   1, 2) are worth landing in bmac-core regardless, since they are version-independent and already proven. Record
   them in docs/upstream/patches.md when they are committed on a core task, not in this spike.
3. **Route C's world-start gap is a `libmaesdk.so` compatibility problem, not a protection problem.** Before any
   bmac work on items 5–8, Nasir decides the terms question above (mixing an older library into a newer release).
   If that is acceptable, the next spike is: find the newest older game whose `libmaesdk.so` both loads under the
   core and carries 1.26.71.1 to a loaded world, and record how narrow that window is.
4. **Keep route D closed** unless and until Nasir both answers the terms question and there is no library
   substitute, because it is the one route that works on the protection itself.

ADR-009 and ADR-010 stand. ADR-010's negative headline ("the latest release is out of reach of the core alone") is
now narrower: it is within reach to the start screen with source-only substitutes, and out of reach to a loaded
world only for want of a version-matched `libmaesdk.so`.

## Consequences

Easy:

- The start-up, graphics and protection chain all work for the newest release; a loaded world is the only missing
  piece, and the missing piece is well understood.
- Nothing in this route requires running a prebuilt third-party binary or touching the protection's logic.

Hard:

- Route C is per-release fragile in three places (PairIP layout, PlayFab exports, `libmaesdk.so` fit), and the
  `libmaesdk.so` fit may have no solution for some releases.
- It depends on fetching two libraries to the user's machine (one MIT, one a game file) and on building the mod
  from source, none of which bmac does today.
- The terms question is now concrete and squarely ADR-005's: running one release's game with another release's own
  library, both the user's own, swapped in by the launcher.

Follow-up work carries forward as ADR-010 follow-ups 1, 2, 7 (prepared / unchanged) plus items 5–8 above (blocked
on the terms decision). Still to settle: whether any older `libmaesdk.so` carries 1.26.71.1 to a loaded world, and
how that window moves per release.
