# Running the latest release to the start screen (1.26.71.1)

How far bmac-core gets with the newest release once the PairIP-protected libraries are handled, found in spike
S-11 on 2026-12-18 (Apple M2 Max, macOS 27.2.1). The decision and options are in
[ADR-011](../decisions/ADR-011-latest-release-run.md); the groundwork is [ADR-010](../decisions/ADR-010-latest-release.md)
and [latest-release.md](latest-release.md) (S-10). Result in one line: **1.26.71.1 starts, renders at OpenGL ES 3.1,
and reaches its first-run start screen; pressing "Play Minecraft" (create first world) raises the game's generic
"Something went wrong" dialog.** This is the first time any 1.26.x release has reached its own UI on this Mac.

All work was in scratch: a build of the core from upstream source, the compatibility mod built from its public
source with its Google Play part compiled out, Microsoft's public PlayFab release, and an older game version's
`libmaesdk.so` that bmac downloaded with Nasir's account. Nothing was copied into the repo or into bmac-core, no
licence or integrity check's result was faked or skipped, and no prebuilt third-party binary was run. Scratch paths
are shortened to `<scratch>`, bmac's Application Support folder to `<data dir>`.

## What reached the screen

With the scratch build below and the three substitute libraries in place, the client loaded the game, ANGLE's
Vulkan backend came up on MoltenVK, and the log carried the line S-10 could never obtain:

```
[GL] Version: OpenGL ES 3.1 (ANGLE 2.1.44625 git hash: f32fc54c74d9)
[GL] Renderer: ANGLE (Apple, Vulkan 1.1.334 (Apple M2 Max (0x1B020208)), MoltenVK-0.2.2209)
```

The game then ran `android_main`, initialised JNI, created the window, and the new oreui start screen (the
"new player path" first-run flow) appeared. pid 44683 was left at this screen for the main session to screenshot
(it idles at ~190 MB after the dialog). So ADR-009's expectation holds in the narrow sense: a real ES 3.1 context
is what 1.26.x needs to render. The unsupported-device notice of S-9 (a 1.21.x path) did not appear; the 1.26.x UI
has its own first-run flow instead.

## The scratch build

The build is S-10's `up-fix`: upstream's `mcpelauncher-manifest` `ng` with three submodules moved to their
`master`/head commits (mcpelauncher-core `5ef097d`, libc-shim `72cb73d`, mcpelauncher-client `61d957e`), plus the
one-line linker page-rounding fix from S-10 (ADR-010 follow-ups 1 and 2). This is the same build S-10 reached the
PairIP hang on; the difference in S-11 is the three substitute libraries, not the core.

- **Host FMOD (ADR-010 follow-up 4) was not needed to start.** The client's Android-FMOD fallback loads on this
  release and the game ran with it; the missing host symbol only drops the host `libfmod.dylib`, which the client
  already handles. Follow-up 4 remains a quality item (host audio), not a start blocker.
- **The linker fix is load-bearing.** Without it the wrapped libraries' `DT_INIT` segment is mapped non-executable
  and the first protected library faults at load (S-10, blocker 1). With it, each wrapped library's init runs.

## The three substitute libraries

### PlayFab: Microsoft's public build, version 1.9.5 or newer (not the mod's pin)

The game's own `libPlayFabMultiplayer.so` is PairIP-wrapped. The compatibility mod's approach is to load
Microsoft's public, unwrapped build under the same soname before the game loads, so the game's dependency resolves
to it. Which public version matters:

- The game's wrapped copy exports 98 symbols, including ten `PFPubSub*` entry points, and reports an internal
  version string `1.3.2`.
- Public PlayFab **1.9.0** exports only 88 of those: it has no `PFPubSub*` symbols. With 1.9.0 the game crashed on
  its first HTTP completion, inside PlayFab's embedded HTTP-client code (run c3).
- Public PlayFab **1.9.5** and **1.9.8** export the same 98 symbols as the game's copy, `PFPubSub*` included, and
  carry the same internal `1.3.2`. With 1.9.5 the game ran to the start screen (run c4).

So the mod's pinned PlayFab (its README names v1.8.4; its Makefile v1.9.0) is too old for 1.26.71.1. The library to
supply is 1.9.5 or newer. The public releases are MIT; downloads recorded below.

### libmaesdk: an older game's copy, because the current one needs PairIP to finish it

`libmaesdk.so` is the Microsoft 1DS/Aria telemetry SDK (`Microsoft::Applications::Events`), also PairIP-wrapped.

- 1.26.71.1's own `libmaesdk.so` leaves 188 of its imports undeclared in the relocation table, for PairIP's program
  to fill at load. Under the core nothing fills them, so a call through one faults (S-10, blocker 2). It cannot be
  used as shipped.
- The compatibility mod's answer is to use an **older** game version's `libmaesdk.so`, one whose imports are all
  declared. 1.26.0.2's copy declares all 6426 of its jump-slot relocations, so it loads and links under the core
  with nothing left for PairIP to fill. bmac downloaded 1.26.0.2 with Nasir's account for this (`bmac versions
  download 1.26.0.2`, 5 files, 933.6 MB).

That older `libmaesdk.so` is itself still PairIP-wrapped: its `DT_INIT` calls `libpairipcore`'s `ExecuteProgram`,
and at load that call returned success (see "Integrity ran as designed" below). What is wrong with it is not
integrity but age: it is the 1.26.0.2 telemetry SDK running under the 1.26.71.1 game.

### libpairipcore: the game's own, unchanged

`libpairipcore.so` is loaded from the game folder as shipped and run as the game intends. It was not modified,
stubbed, or bypassed.

## Integrity ran as designed; nothing was faked

The point S-10 left open — whether the game's own `libminecraftpe.so` PairIP start-up would block — resolved in the
affirmative for "it runs". At load, `libpairipcore`'s `ExecuteProgram` was called once per wrapped library, each
time with that library's own byte block and load address (the blocks correspond to the opaque files the game ships
under `assets/`, named with the same random strings). For both the older `libmaesdk.so` and the game's
`libminecraftpe.so`, `ExecuteProgram` returned a non-zero result and the game proceeded. In other words, once the
linker bug was fixed so the init code was executable, the protection's own program ran to completion and admitted
the libraries. No result was patched, faked or skipped, and route D (making PairIP's program run some other way)
was not needed and not attempted.

## Why "Play Minecraft" fails

On the first-run start screen, "Play Minecraft" is the onboarding summary's button; its handler creates and starts
the player's first local world (the oreui bundle's world-create command). It raised the game's generic error modal
("Something went wrong" / "Please try again later" / "Close", the `GenericErrorMessageModal`/`unknownErrorModal`
strings). This is **not** Play Integrity:

- Integrity already passed at load (above), and the whole UI rendered.
- The two groups of start-up noise are red herrings. The "Missing native symbol" lines (`nativeInitializeXboxLive`,
  `nativeinitializeLibHttpClient`, `PlayIntegrity_nativePlayIntegrityComplete`, the XAL ones) are present in exactly
  the same form in 1.21.72.01, which plays to a loaded world, so they are benign: the client registers a superset
  of possible native methods and tolerates absent ones.
- The one concrete malfunction is the substitute library's age: the older `libmaesdk.so`'s telemetry SDK fails to
  open its SQLite store (`EventsSDK.SQLiteDB Failed to open database file: (14)`, then `No database could be
  opened`). That is harmless to rendering but shows the 1.26.0.2 SDK does not fit the 1.26.71.1 game. World create
  and start exercise far more of that mismatched surface, and that is the most likely cause of the failure. No
  native log line accompanies the click because the failure is reported in the oreui webview layer.

So route C gets the newest release to its start screen but not yet to a loaded world, and the gap is library
version-compatibility, exactly ADR-010's recorded route-C risk ("whether old libraries stay compatible with each
new release is unknown"), not the protection.

## Runs

Every run used the `up-fix` client, fresh per-run data/cache and `XDG_DATA_HOME`/`XDG_CACHE_HOME`, 1280x720, from
`$HOME`, with the mod and its `patches/` folder in the run's `mods/`. Runs c3 and c4 used a composed game folder
(the 1.26.71.1 folder with its `libmaesdk.so` replaced by a symlink to 1.26.0.2's) so the game's own dependency
resolution picked up the older library, which is what upstream's mod does by copying files into the game folder.

| Run | Substitutes | Outcome |
|---|---|---|
| c1 | mod + PlayFab 1.9.0, game's own libmaesdk | PlayFab loads from `patches/`; hang in `libmaesdk.so` (its 188 undeclared imports), as S-10 |
| c2 | mod + PlayFab 1.9.0 + preload of 1.26.0.2 `libmaesdk.so` | Starts, ES 3.1 line, then a null call inside the older libmaesdk's own sqlite path (the core reroutes only a small sqlite symbol set, and only for the game's direct dependencies) |
| c3 | composed folder (libmaesdk 1.26.0.2) + PlayFab 1.9.0 | ES 3.1, further into start-up, then crash in PlayFab on first HTTP completion (1.9.0 lacks `PFPubSub*`) |
| c4 | composed folder (libmaesdk 1.26.0.2) + PlayFab 1.9.5 | **Start screen reached**, ES 3.1, renders; "Play Minecraft" → generic error. pid 44683 left running |

## Downloads

Microsoft's PlayFab releases (github.com/PlayFab/PlayFabMultiplayer, MIT), asset
`Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip`:

| Version | Zip bytes | Zip sha256 | `bin/arm64-v8a/libPlayFabMultiplayer.so` sha256 |
|---|---|---|---|
| v1.9.0 | 20,041,591 | `6dff4f4462c2eec66fa2ccdf7545b20fe3eb532dce83ca1c3e9090b9ba0d2292` | `e2f08f307fa7142b063accbb7a2934e15ab78e9018dd4016fa1a90d0ef578430` |
| v1.9.5 | 20,552,544 | `e70add39aac064af3f0d73844091d4ac60fea114256748ddd09e1e5ea0221541` | `09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab` |
| v1.9.8 | 20,940,780 | `8e6c54964ff190ea6adf8c00113c7d8b64b911ac4d8c9c3c23d881ddb175b2a0` | `6b3d6198c0348a065a8771ff4f90037a8ccc7efa7e321896e50e1906d2d52a64` |

Older game version, via `bmac versions download 1.26.0.2` with Nasir's account, into
`<data dir>/versions/1.26.0.2` (5 files, 933.6 MB; a game version, so it stays outside the repo):

| File | sha256 |
|---|---|
| `lib/arm64-v8a/libmaesdk.so` | `2f0c734b3596758303b5bc884c02cc85b659ac97a173470b4add83a757291c87` |

The `mvk-angle` MoltenVK/ANGLE set is the one recorded in [latest-release.md](latest-release.md) (S-10), copied from
the installed upstream launcher app with Nasir's go-ahead; unchanged here.

## Not reached

- A loaded world, and the start screen's own flow after "Maybe later": both need the UI driven (held by the main
  session through Deskward) and, for a world, a `libmaesdk.so` that matches 1.26.71.1, which does not exist in
  unwrapped form.
- Whether a newer substitute `libmaesdk.so` (from a game version closer to 1.26.71.1 whose imports are still fully
  declared) would carry the world-start path: untested; it depends on finding such a version.
- What the released mod binaries add over their public source (not downloaded or run).
