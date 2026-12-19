# ADR-010: Running the latest game release

Status: proposed (negative result; decisions for Nasir below)
Date: 2026-12-18
Spike: S-10 (docs/tasks/S-10-latest-release.md)

## Context

Nasir, 2026-12-18: the priority is the latest Minecraft releases. ADR-009 was accepted on the expectation that a
real OpenGL ES 3.1 context (ANGLE on Vulkan over MoltenVK) both clears the unsupported-device notice and runs
1.26.x. S-10 was to prove that on the newest release from bmac's own download and list what bmac must change.

It could not be proved. Measurements, logs and sources are in
[docs/upstream/latest-release.md](../upstream/latest-release.md). In short:

- **Download: works.** The newest release is **1.26.71.1** (version code 972607101). `bmac versions download`
  fetched 12 files, 1065.0 MB, in 130 s into the versions folder (1.2 GB on disk). The folder keeps
  `AndroidManifest.xml`, which is what the client needs to recognise a 1.26.10+ game; no extraction change is
  needed.
- **MoltenVK set: loads.** With upstream's `mvk-angle` folder at `../Frameworks/mvk-angle` beside the client,
  MoltenVK 1.4.1 creates a Vulkan device on the M2 Max and a 2560x1440 swapchain. The client sets the graphics
  environment itself; the launch needs only `XDG_DATA_HOME` and `XDG_CACHE_HOME`, as in S-8.
- **Game start: fails on every build.** No `OpenGL ES 3.1` line, no main menu, no notice check, no world.

| Build | Outcome with 1.26.71.1 |
|---|---|
| bmac-core pin `fb58aa2` | Stops: `pthread_sigmask` missing, "wait for an update to support the new release" |
| bedrock-mc `agent` `ecc69c3` | Crashes (signal 10) while loading the game's libraries |
| Upstream `fb58aa2` with mcpelauncher-core `5ef097d`, libc-shim `72cb73d`, mcpelauncher-client `61d957e` (the newest upstream code there is) | Same crash |
| The same plus a one-line linker change made in scratch | Gets further, then hangs in `libPlayFabMultiplayer.so` |
| The same plus upstream's compatibility mod, built from its public source | Mod loads and does nothing for this version; same hang |

Two separate causes:

1. **A linker bug on macOS arm64.** The core's Android linker rounds the writable part of a library one 16 KiB
   page too far, so a code segment placed after the data, which the protected libraries have, becomes
   non-executable. One line in the nested submodule `mcpelauncher-linker/bionic` fixes it. Not upstream.
2. **Google Play's PairIP protection.** `libPlayFabMultiplayer.so`, `libmaesdk.so` and `libminecraftpe.so` are
   wrapped by `libpairipcore.so`. The first two leave part of their imports (134 and 188) for PairIP's own program
   to fill in at load time, and under the core it does not, so the first call through one of them faults.
   Upstream's open issues 2007 and 2170 describe the same fault from 1.26.33 onwards.

Upstream does not solve PairIP in the core. It ships a separate mod, minecraft-linux/mcpelauncher-updates (MIT),
which **replaces** protected libraries with unprotected ones: Microsoft's public PlayFab build, and for
`libmaesdk.so` a copy taken from game 1.26.0.2 that the mod downloads from Google Play with the user's Google
token. Its public source covers version codes up to 1.26.02.x (an open pull request: 1.26.45.x), its README says
the source "contains less code than the releases", and its releases stop at 1.26.40.30. Nothing public covers
1.26.71.1.

## Options

| | Route | What it takes | Risks and open points |
|---|---|---|---|
| A | Wait for upstream | Nothing now. Track issues 2007 and 2170 and the mod's releases; re-run this spike's launch when one names 1.26.7x on macOS arm64 | No date. Upstream's macOS arm64 range is still 1.19.70 to 1.21.73 in its README. The fix may arrive only as a prebuilt mod |
| B | Use upstream's mod as released | Download the prebuilt mod and place it in the data folder's `mods/` | A binary whose source is incomplete by its own README, loaded into the game process. Its public part asks the launcher for the Google token, checks a device in, uploads a device configuration and **accepts Google Play's terms without asking**, and writes libraries into the game folder. Does not cover 1.26.71.1 today. Needs a credentials helper bmac does not have |
| C | Build the mod from public source, without its Google Play part, and supply the unprotected libraries ourselves | The linker fix; the libc-shim and core bumps; the mod built with the Android NDK (works here: 32 s); Microsoft's public PlayFab library (MIT, 19.7 MB zip, not downloaded); the mod's version window widened; an unprotected `libmaesdk.so` from somewhere | `libmaesdk.so` is the gap: the only known source is an older game version's copy. Whether old libraries stay compatible with each new release is unknown. `libminecraftpe.so` still runs PairIP's program at load, and whether that must succeed is unknown. Each new release can break it |
| D | Make PairIP's program run correctly under the core | Reverse-engineer what `libpairipcore.so` expects from the system and provide it | Working on Google's integrity protection directly. Largest effort, least predictable, and the terms question is sharpest here |
| E | Support the newest release that needs none of this | Find the last release before the protected imports (issue 2007 puts the fault at 1.26.33.1 already; 1.26.10 to 1.26.3x are untested) and prove ES 3.1 there | Not "the latest". Google Play may stop serving old versions. Does not move with new releases |

Questions these raise that are Nasir's to decide, under ADR-005, not engineering calls:

- **Terms.** B, C and D all make a Play-protected game run by replacing or satisfying its integrity protection.
  Whether that is acceptable under Google Play's and Minecraft's terms, for a user who owns the game, is not
  something this spike can answer. ADR-002 already records the account risk of the download itself.
- **Redistribution.** Microsoft's PlayFab library is MIT. An unprotected `libmaesdk.so` taken from a game version is
  a game file: bmac may not ship it (CLAUDE.md, hard rule 1), so it could only ever be fetched to the user's
  machine. The `mvk-angle` libraries remain the Microsoft-signed Edge build of ADR-001, still open in ADR-005.
- **Trust.** Loading upstream's prebuilt mod means running code bmac cannot build or read in full.

## Decision

Recommended, for Nasir to confirm or change:

1. **Do not claim 1.26.x support.** `compat.rs` keeps 1.19.70 to 1.21.73, and the default version list keeps
   hiding 1.26.x, until a launch is proved.
2. **Option A as the default, with the two changes that do not depend on PairIP prepared now**, so bmac is ready
   when a route exists: the linker fix and the submodule bumps (follow-ups 1 and 2).
3. **Option E as the next spike**, because it is the only route that can show ES 3.1, the main menu and the
   notice on this Mac without touching the protection: try the releases between 1.26.10 and 1.26.3x.
4. **Options B, C and D only after Nasir answers the terms question.** If he allows an experiment, C is the one to
   try first: every part of it is source bmac can read, and its Google Play part stays off.

ADR-009 stays accepted as written (real ES 3.1, option C there), but its expectation is narrower than hoped: a
working ES 3.1 stack is necessary for 1.26.x and not sufficient. The notice stays on 1.21.x until either a 1.26
version runs or ADR-009's option A is revisited.

## Consequences

Easy:

- The download path needs nothing for 1.26.x: licence check, 12 files, manifest kept.
- The launch command is S-8's without the two graphics variables. For 1.26.10+ the client finds `mvk-angle`
  relative to its own binary, which fits a bundled `Contents/Frameworks/mvk-angle`.
- The MoltenVK half of ADR-009's option C works on this hardware as far as creating the device and swapchain.

Hard:

- The latest release is out of reach of the core alone, and upstream's only route is a partly closed mod that is
  two minor lines behind.
- Every Play release can change what is protected. Supporting "the latest" means repeating this work per release,
  or depending on upstream's mod cadence.
- On the newest upstream core a failed start can hang at 100% CPU with an empty window instead of exiting, so the
  launcher cannot rely on the exit code (51) to report an unsupported version.

Follow-up work, task-sized. Items 1 to 4 are independent of the terms question.

1. **bmac-core: linker fix.** One-line patch in `mcpelauncher-linker/bionic` (`linker/linker_phdr.cpp`, the macOS
   arm64 remap of writable segments). The submodule is nested two levels down, so bmac-core needs its own fork of
   minecraft-linux/android_bionic or a patch applied by `scripts/fetch-core.sh`; record it in
   docs/upstream/patches.md and offer it upstream. Check 1.21.72.01 still starts.
2. **bmac-core: move the pin.** mcpelauncher-core to `5ef097d`, libc-shim to `72cb73d`, mcpelauncher-client to
   `61d957e` (upstream `master` heads; the manifest itself has no newer commit), then update `core.lock` and
   docs/upstream/core-build.md. Check 1.21.72.01 still starts.
3. **bmac-core or launcher: no silent hang.** Give the game start a deadline, or patch the fault handler so a
   repeated fault ends the process, so an unsupported version produces an error.
4. **Host FMOD.** The `libfmod.dylib` in mcpelauncher-mac-bin lacks a symbol 1.26.71.1 imports, so the client
   falls back to the Android FMOD. Decide with ADR-005's FMOD question whether to supply a newer one.
5. **Spike: the newest release that starts without the mod** (option E). Download candidates between 1.26.10 and
   1.26.3x, launch with follow-ups 1 and 2, and record `OpenGL ES 3.1`, the main menu, the notice and a world.
6. **`mvk-angle` for bmac.** Fetch upstream's `mvk-angle.zip` by hash at setup, or build a Vulkan-backend ANGLE
   and take MoltenVK from Khronos. Blocked on ADR-005 (the Edge-derived ANGLE). Only worth doing once a 1.26
   version runs.
7. **`compat.rs` and the version list.** Raise the supported range only to what follow-up 5 proves, and mark
   newer versions as not yet supported in the UI rather than offering a download that cannot start.
8. **Launch environment for M1.** `XDG_DATA_HOME` and `XDG_CACHE_HOME` set by the launcher (ADR-001); no
   `DYLD_LIBRARY_PATH` or `ANGLE_DEFAULT_PLATFORM` for 1.26.10+; the client and `Frameworks/mvk-angle` laid out as
   `bin/` and `Frameworks/` siblings.
9. **Stale Keychain items.** Accounts stored before T-028 leave ten per-value items in the login keychain that
   current builds never read, so the user looks signed out and the old tokens stay behind until a sign-out.
   Decide between deleting them on first run, migrating them, or documenting the sign-out. S-10 left them
   untouched.
10. **If Nasir allows it: spike option C.** Download Microsoft's PlayFab release (github.com/PlayFab/PlayFabMultiplayer
    v1.8.4, `Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip`, 19,678,352 bytes), build the mod from
    source with its Google Play part off, and see how far 1.26.71.1 gets and what `libmaesdk.so` needs.
11. **Watch upstream.** Issues 2007 and 2170 in mcpelauncher-manifest, pull request 4 and the releases of
    mcpelauncher-updates.

Still to check: everything S-10 was meant to show on a 1.26 version (ES 3.1, main menu, notice, world); why
PairIP's program leaves the imports empty; what upstream's released mod contains beyond its source.

## Later note
- 2026-12-19, T-073 (Nasir's decision): the 1.19.70 to 1.21.73 range is gone from `compat.rs`; only versions with a
  launch recipe are listed. This replaces follow-up 7's "keep the range".
