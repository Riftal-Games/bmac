# ADR-009: The "This device is no longer supported" notice

Status: accepted, option C only (Nasir, 2026-12-18: support the latest releases; option A for 1.21 is not pursued; follow-up S-10)
Date: 2026-12-18
Spike: S-9 (docs/tasks/S-9-device-support-notice.md)

## Context

Under bmac-core, game 1.21.72.01 shows "This device is no longer supported." on the main menu, saying support
ended in March 2025 and this is the device's final update (S-8). Worlds still play. The question: which value
triggers it, what clearing it would take, and what keeps newer game versions running.

The full findings, addresses and run table are in
[docs/upstream/device-support.md](../upstream/device-support.md). In short:

- The game compares a **server tier** with a **device tier**. The server tier is the treatment `mc-sunsetting_6`
  from `authorization.franchise.minecraft-services.net/api/v1.0/session/start`, stored as `realms_sunset_tier`.
  The device tier is computed by the game's `AppPlatform_android` as the lowest of a memory tier, an Android API
  level tier and a GL version tier. Tier 7 means supported and never shows the notice.
- Under bmac-core the memory tier is 7 (`hw.memsize`, 32 GiB here) and the API level tier is 7 (`SDK_INT` 32).
  The GL version tier is 6, because ANGLE `metal-freeze` reports `OpenGL ES 3.0.0 (ANGLE 2.1.24882 ...)` and the
  game tests that string for the prefix `OpenGL ES 3.0`.
- The server sends tier 6 whatever memory is reported (2, 4 and 32 GiB); it is not sent the GL version, API level
  or model. Removing the treatment does not help: a missing tier (-1) passes the game's unsigned "above 6" test.
- With the reported version string changed to `OpenGL ES 03.0.0 (ANGLE ...)`, which parses as 3.0 but does not
  start with `OpenGL ES 3.0`, the notice did not appear (run `gl-03`, screenshot by the main session: start screen,
  then main menu, no notice for more than 10 s). That run closed the sign-in prompt with X; the runs that
  showed the notice used "Maybe later" (caveat in device-support.md). Claiming ES 3.1 crashes the renderer; a
  string that does not read as a version crashes too.

The notice reflects a real limit. The upstream README gives 1.21.73 as the last macOS arm64 version on ANGLE Metal
because later versions need OpenGL ES 3.1; upstream runs 1.26.10 and later on a Vulkan-backend ANGLE over MoltenVK
(ADR-001, "ANGLE and MoltenVK"). Hiding the notice does not make a later version run.

## Options

| | Route | Cost | Risks | Clears the notice | Runs later versions |
|---|---|---|---|---|---|
| A | bmac-core patch: report `GL_VERSION` with `OpenGL ES 3.0` rewritten to `OpenGL ES 03.0` | One small client patch (below), one concern, rebases cheaply | Shader-cache key changes once; unknown other readers of the string; telemetry carries the odd string; the game's prefix test may change in other versions | Yes for 1.21.72.01 (`gl-03`) | No |
| B | Leave it: the player ticks "Don't show this again" | None | Not tested whether it persists or hides the Play and Settings warning lines; first launch still shows it | Partly, not verified | No |
| C | Real OpenGL ES 3.1: Vulkan-backend ANGLE over MoltenVK, as upstream does for 1.26.10+ | Ship an `mvk-angle` set (ADR-001: upstream uses a prebuilt Microsoft-signed Edge ANGLE plus MoltenVK 1.4.1; no public source recipe); the client already looks for `../Frameworks/mvk-angle/` | Redistribution of the Edge binaries is open (ADR-005); building it ourselves needs the Metal-less Vulkan ANGLE build and MoltenVK; Vulkan-on-Metal translation costs; does the client use it for 1.21.x too | Expected (a string starting `OpenGL ES 3.1` falls to tier 7), not tested | Expected, per upstream (mcpelauncher-client PR 158 log: ES 3.1, game 1.26.60.4); not tested here |
| D | ANGLE Metal with ES 3.1 | Build a newer ANGLE (needs Xcode's Metal toolchain, not installed here; ADR-001) | Whether ANGLE's Metal backend exposes ES 3.1 well enough for RenderDragon is not known | Expected if it reports 3.1 | Unknown |
| E | Patch the game: make `AppPlatform_android` vtable slot `0x768` return 7 | Address per game version (the vtable symbol is not exported; the client's own vtable patch for this class already fails: `vtable _ZTV21AppPlatform_android23 not found`) | Version-specific addresses, edits game code in memory | Yes | No |
| F | Rewrite the server treatment | Shown not to work (`drop-treatment`) | | No | No |

## Decision (recommended)

1. **For 1.21.x now: option A**, a one-concern bmac-core patch that rewrites the reported GL version prefix. It is
   the smallest change that clears the notice, it does not touch game code or server traffic, and it keeps the
   reported version at 3.0, which is what the renderer actually gets.
2. **For later game versions: option C**, an ES 3.1 graphics stack, as its own spike once Nasir has downloaded a
   later version and decided the `mvk-angle` redistribution question in ADR-005. The notice disappears there on
   its own, because the version string starts with `OpenGL ES 3.1`. Option A is then a no-op for those versions.
3. Keep the patch behind no flag, but record it in docs/upstream/patches.md when it lands, and drop it if bmac stops
   supporting 1.21.x.

Nothing in this ADR is committed to bmac-core. The patch below is described, not quoted: if Nasir accepts it, the
code lands in bmac-core with its own commit and a row in docs/upstream/patches.md. The experiment that backs it
used an environment switch in a scratch build (next section).

### Recommended patch (option A), not yet applied

One file in bmac-core changes: `mcpelauncher-client/src/fake_egl.cpp`. Its `eglGetProcAddress`, which already
serves the game's GL entry points, hands the game a wrapper for `glGetString` instead of the real function. The
wrapper calls the real `glGetString` and passes every result through unchanged, except `GL_VERSION` (`0x1F02`)
values that start with `OpenGL ES 3.0`: for those it returns the same string with that prefix replaced by
`OpenGL ES 03.0`, so ANGLE `metal-freeze`'s `OpenGL ES 3.0.0 (ANGLE 2.1.24882 git hash: c7068f790980)` becomes
`OpenGL ES 03.0.0 (ANGLE 2.1.24882 git hash: c7068f790980)`. The renderer keeps the returned pointer
(`ctx+0x930`), so the rewritten string has to stay allocated for the life of the process. A comment at the wrapper
should point to docs/upstream/device-support.md for why.

Cost: about 20 lines in one file, one commit. The client's own `[GL] Version` log line goes through the same
function and will show the rewritten string.

Risks, in order:

- **Shader cache.** The game hashes the version string into its shader-cache key (`glGetString` caller at
  `0xcf35ca0`). Existing caches miss once after the patch and are rebuilt. Harmless, but the first launch is slower.
- **Other readers.** A string that does not read as a version crashed the game (`gl-string`), so something parses
  it. `03.0.0` parsed in `gl-03` through start-up and the menus; a world load, Settings > Video and the Realms and
  Marketplace screens were not covered.
- **Telemetry.** The string may reach Microsoft's telemetry as reported; it then misdescribes the GPU slightly.
- **Other versions.** The prefix test is per game build. Each new supported version needs the check repeated
  (search the library for `OpenGL ES 3.0` and `OpenGL ES 2`, see device-support.md).
- **Honesty.** The notice is true for ES 3.0: 1.21.73 is the last version upstream runs on ANGLE Metal. bmac's UI
  should not imply later versions will run on this graphics stack (ADR-008's Available list already hides
  versions marked won't run).

### Experiment build (scratch, not committed anywhere)

The experiments ran on a scratch copy of bmac-core's client (`mcpelauncher-client` `7890498`) with switches read
from the environment. The full experiment diff stays outside this repo, in the spike's scratch folder; none of it
is meant for bmac-core as written. What each switch changed:

| Switch | File and function in bmac-core | What it does |
|---|---|---|
| `BMAC_S9_HTTPLOG` | `src/jni/lib_http_client.cpp`, `HttpClientRequest` (URL, request body, reply chunks, after `curl_easy_perform`) | Logs method, URL without query and status for every request; for `*.minecraft-services.net` and PlayFab also the request and reply bodies, with every id, token, key, ticket, name and any value over 40 characters replaced by `<redacted>`. `src/fake_assetmanager.cpp`'s `AAssetManager_open` also logs opens of `sunset_*` textures (they load at start-up, so they are not a signal) |
| `BMAC_S9_DROP_SUNSET` | same file, `write_callback` and `doRequestAsync` | Holds back the `session/start` reply, renames `"mc-sunsetting_N"` and `"sunsettingN":` (N 1 to 9), then passes it to the game |
| `BMAC_S9_TOTAL_MEMORY` | `src/jni/main_activity.cpp`, `MainActivity::getTotalMemory` | Returns the given byte count instead of `hw.memsize` |
| `BMAC_S9_SDK_INT` | same file, `BuildVersion::SDK_INT` | API level instead of 32 |
| `BMAC_S9_DEVICE_MODEL`, `BMAC_S9_ANDROID_VERSION`, `BMAC_S9_CHROMEBOOK` | `src/jni/main_activity.h`, `MainActivity::getDeviceModel`, `HardwareInfo::getAndroidVersion`, `MainActivity::isChromebook` | Return the given model, version string and Chromebook flag instead of `macOS`, `macOS`, true |
| `BMAC_S9_GL_VERSION` | `src/fake_egl.cpp`, `eglGetProcAddress` | Hands the game a `glGetString` wrapper that returns the given string for `GL_VERSION` |
| `BMAC_S9_FAKE_GLES31` | same | The wrapper returns `OpenGL ES 3.1 ...` for `GL_VERSION` and `OpenGL ES GLSL ES 3.10 ...` for `GL_SHADING_LANGUAGE_VERSION`, and a `glGetIntegerv` wrapper reports 1 for `GL_MINOR_VERSION` |
| `BMAC_S9_GL_LOGCALLERS` | same, plus `src/main.cpp` (keeps the game library's base address after loading it) | Logs each game caller of `glGetString(GL_VERSION)` as an offset in `libminecraftpe.so` |

Licence note for Nasir (CLAUDE.md rule 3, ADR-005): the recommended patch and the experiment switches are changes
to GPL-3.0 client files. This ADR describes them in prose and quotes none of their code; the code itself belongs in
bmac-core. Decide whether describing core changes at this level in the launcher repo is fine.

## Testing a newer game version

Needs, in order:

1. Nasir downloads a later version through bmac (signed in; S-9 did not download anything). A 1.21.8x build
   shows whether ES 3.0 still starts at all; a 1.26.x build matches upstream's `mvk-angle` path.
2. An ES 3.1 stack next to the scratch client: `<client dir>/../Frameworks/mvk-angle/` with `libEGL.dylib`,
   `libGLESv2.dylib`, `libMoltenVK.dylib` and `MoltenVK_icd.json` (ADR-001). Copying them from the installed
   upstream app into a scratch folder needs Nasir's permission, as S-8's ANGLE copy did.
3. A launch with fresh data folders, as in device-support.md, checking: `[GL] Version` starts with
   `OpenGL ES 3.1`; `realms_sunset_tier` and the `mc-sunsetting_*` treatment for that `gameVersion`; a screenshot
   for the notice; a world load.
4. The same version on ANGLE `metal-freeze`, to record how it fails on ES 3.0.
5. In the new library: whether the device tier function still tests `OpenGL ES 2` and `OpenGL ES 3.0`, or adds
   `OpenGL ES 3.1` (search the strings and their code references as in device-support.md).

## Consequences

- bmac-core gains its first behaviour patch beyond build fixes, if Nasir accepts option A. It goes in
  docs/upstream/patches.md with its own commit.
- The supported game range stays 1.21.x on ANGLE Metal until option C is built and tested. ADR-001's open item
  "ES 3.1 on a 1.26.x build" becomes the path for later versions.
- Open: the `mvk-angle` redistribution question (ADR-005); whether "Don't show this again" is enough for
  players without a patch.
