# The "This device is no longer supported" notice

What makes game 1.21.72.01 show the notice under bmac-core, and what it reads. Found in spike S-9 on
2026-12-18 by reading the game library on disk and by experiments in a scratch build of the client.
The decision and the recommended fix are in [ADR-009](../decisions/ADR-009-device-support-notice.md).

Sources:

- Game library: `lib/arm64-v8a/libminecraftpe.so` of 1.21.72.01, as downloaded by bmac. Read with `strings` and
  `objdump -d` (Apple's llvm-objdump). Addresses below are virtual addresses in that file. Its symbols are
  stripped, so function names are inferred from strings, RTTI names and what the code does.
- Client: bmac-core at `fb58aa2`, submodule `mcpelauncher-client` at `7890498`, files named below.
- Run logs: a scratch build of that client with the S-9 test switches (described in ADR-009; the code stays
  outside this repo), started as in
  [core-build.md](core-build.md) with fresh `-dd`, `-dc`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` folders per run.

## The notice

Text keys, from `assets/resource_packs/vanilla/texts/en_US.lang`: `sunsetting.popup.title` ("This device is no
longer supported."), `sunsetting.popup.sunset.device` (support ended in March 2025, this is the final update),
`sunsetting.popup.pendingSunset.device`, and VR variants (`windows_xr`, `psvr`). The dialog is
`patch_notes.sunsetting_screen` in `ui/patch_notes_screen.json`, with More Info, Continue and a
"Don't show this again" toggle (`sunsetting_do_not_show_again`). The Play and Settings screens also bind
`#device_sunsetting` for a warning line.

It is shown on the main menu once the sign-in prompt is closed. Worlds still play.

## How the game decides

Two values, one from Minecraft's server and one from this device, compared on the client.

### 1. The server tier: the treatment `mc-sunsetting_<N>`

At start-up, signed out, the game posts to
`https://authorization.franchise.minecraft-services.net/api/v1.0/session/start`. Its `device` object, as sent
under bmac-core (ids and tokens redacted in the log):

```
{"applicationType":"MinecraftPE","capabilities":null,"gameVersion":"1.21.72","id":"<redacted>",
 "integrityToken":"<redacted>","memory":"34359738368","platform":"Android","playFabTitleId":"<redacted>",
 "storePlatform":"android.googleplay","treatmentOverrides":null,"type":"Android"}
```

No graphics, Android version or model is sent. The reply's `treatments` list carries `"mc-sunsetting_6"` and its
`configurations.minecraft.parameters` carry `"sunsetting6":"true"`. The game keeps the list in
`treatments/treatment_packs2/treatment_tags.json` and `minecraftpe/Flighting/currentTreatments`.

The treatment callback (`SunsettingManager`'s listener on `FlightingService`, code at `0x6f5186c`) builds the
name `mc-sunsetting`, reads the number after `mc-sunsetting_` from the list (`0x6f1dc14`, -1 when absent) and
stores it in the option `realms_sunset_tier` (option id `0x204`), saved in
`games/com.mojang/minecraftpe/options.txt`.

### 2. The device tier: `AppPlatform_android`, vtable slot `0x768`

The `AppPlatform_android` vtable (RTTI name `19AppPlatform_android`, vtable at `0xea4de50`) has at offset
`0x768` a function at `0xcae6038` that returns the device's tier: the lowest of three, where 7 means supported.
The base `AppPlatform` returns 7 (`0x5a13754`).

| Input | Read from | Tiers | bmac-core reports | Tier |
|---|---|---|---|---|
| Total memory | `AppPlatform_android` vtable slot `0xa8` | 0 → 7, up to 768 MiB → 1, 768 MiB to 1 GiB → 4, over 1 GiB → 7 | `MainActivity::getTotalMemory()` = `sysctl hw.memsize` (`src/jni/main_activity.cpp`); 34359738368 on the spike Mac | 7 |
| Android API level | a field of `AppPlatform_android` (`+0x528`) | below 23 → 4, 23 to 25 → 5, 26 or 27 → 6, 28 or higher → 7 | `BuildVersion::SDK_INT = 32` (`src/jni/main_activity.cpp:26`) | 7 |
| GL version string | the renderer's copy of `glGetString(GL_VERSION)` | starts with `OpenGL ES 2` → 5, starts with `OpenGL ES 3.0` → 6, anything else → 7 (prefix test at `0xdfbc9ec`, strings at `0x23ff8d0` and `0x2628c41`) | ANGLE `metal-freeze`: `OpenGL ES 3.0.0 (ANGLE 2.1.24882 git hash: c7068f790980)` | **6** |

So the device tier under bmac-core with ANGLE Metal is 6, from the GL version alone.

Other values bmac-core reports that the game can read, none of which enter this function: device model
`macOS` (`getDeviceModel`), `HardwareInformation.getAndroidVersion` `macOS`, `Build.VERSION.RELEASE`
`AndroidX`, `isChromebook` true (`src/jni/main_activity.h`), PlayFab common fields `OSName` Android,
`OSVersion` 12, `DeviceModel` Linux (`src/jni/playfab.cpp`).

### 3. The comparison

The check at `0x6f1e8e8` takes the device tier and returns true (show the notice) when
`realms_sunset_tier > 6` as an unsigned number, or `realms_sunset_tier >= device tier`. Its caller at `0x6f1e0a0`
skips the check, and so never shows the notice, when the device tier is 7 (`0x6f1e20c`).

Two consequences:

- A device at tier 7 never sees the notice, whatever the server sends.
- A missing server tier (-1) counts as "above 6" in the unsigned compare, so removing the treatment does not
  hide the notice on a device below tier 7.

## Experiments

Each run used fresh data folders, so no treatment or option was cached. Logs and data stayed in the scratch
folder. Screenshots were taken by the main session; "notice" is what they showed after the sign-in prompt was
closed.

| Run | Change (switch in the scratch client) | GL version logged | Server treatment | `realms_sunset_tier` | Result |
|---|---|---|---|---|---|
| `baseline` | none | `OpenGL ES 3.0.0 (ANGLE ...)` | `mc-sunsetting_6` | 6 | notice shown, right after the sign-in prompt was closed with "Maybe later" |
| `mem2g` | memory 2 GiB | `OpenGL ES 3.0.0 (ANGLE ...)` | `mc-sunsetting_6` (sent `"memory":"2147483648"`) | 6 | log only |
| `mem4g-android` | memory 4 GiB, `SDK_INT` 34, model `Pixel 8`, Android version `14`, not a Chromebook | `OpenGL ES 3.0.0 (ANGLE ...)` | `mc-sunsetting_6` (sent `"memory":"4294967296"`) | 6 | log only; screenshot blocked by overlapping windows |
| `drop-treatment` | `mc-sunsetting_6` and `sunsetting6` renamed in the `session/start` reply before the game read it | `OpenGL ES 3.0.0 (ANGLE ...)` | renamed (`sunset treatment dropped from the session/start response`) | -1 | notice shown, right after the sign-in prompt was closed with "Maybe later" |
| `fake-gles31` | `GL_VERSION` `OpenGL ES 3.1 ...`, `GL_SHADING_LANGUAGE_VERSION` 3.10, `GL_MINOR_VERSION` 1 | `OpenGL ES 3.1 (S-9 fake ...)` | none (crashed first) | none | crash: `terminating`, `Signal 6 received` |
| `gl-string` | `GL_VERSION` `OpenGL ES (S-9) 3.0.0 (ANGLE ...)` | as set | none (crashed first) | none | crash: `Signal 11 received` |
| `gl-callers` | log the game's callers of `glGetString(GL_VERSION)` | `OpenGL ES 3.0.0 (ANGLE ...)` | `mc-sunsetting_6` | 6 | callers at `0xcf357c4` (renderer set-up, stores the pointer) and `0xcf35ca0` (hashed into the shader-cache key) |
| `gl-03` | `GL_VERSION` `OpenGL ES 03.0.0 (ANGLE 2.1.24882 git hash: c7068f790980)` | as set | `mc-sunsetting_6` | 6 | **no notice**: start screen, then main menu (v1.21.72), more than 10 s. The sign-in prompt was closed with its X, because "Maybe later" did not respond |

Caveat: `gl-03` closed the sign-in prompt with X, the runs that showed the notice with "Maybe later". If the game
shows the notice only after "Maybe later", `gl-03` does not prove the GL version clears it. A rerun of `gl-03`
closed with "Maybe later" settles it.

What the runs show:

- The server sends tier 6 whatever memory the game reports (2, 4 and 32 GiB). Android version, model and API
  level are not sent.
- The server tier is not the trigger on its own: without it the notice still shows (`drop-treatment`).
- The GL version string is: with the same server tier 6 and a string that does not start with `OpenGL ES 3.0`,
  the notice does not show (`gl-03`).
- The game parses the string beyond the prefix test: a string that does not read as a version crashes it
  (`gl-string`). `OpenGL ES 03.0.0` parses as 3.0. Claiming 3.1 makes the renderer use what ANGLE `metal-freeze`
  does not have, and it aborts (`fake-gles31`).
- The renderer takes its ES level from `GL_MAJOR_VERSION` and `GL_MINOR_VERSION` (`glGetIntegerv` `0x821b`, `0x821c`
  after the string reads at `0xcf357c4`), and computes major × 100 + minor × 10 near `0xcf41a58`.

`has_shown_sunset_notice` stayed 0 in every run, including the ones that showed the notice, so it is not a log
signal for "shown"; it is probably set by Continue.

## Not checked

- Whether "Don't show this again" keeps the notice away for good, and whether the Play and Settings warning lines
  stay.
- Whether any other code reads the renderer's stored version string (`ctx+0x930`) in a way that `03.0.0` breaks.
  The runs covered start-up, the start screen and the main menu, not a world.
- Any game version other than 1.21.72.01.
