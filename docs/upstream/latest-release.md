# Starting the latest game release (1.26.71.1)

What happens when bmac-core starts the newest release Google Play serves, found in spike S-10 on 2026-12-18
(Apple M2 Max, macOS 27.2.1). The decision and the options are in
[ADR-010](../decisions/ADR-010-latest-release.md). Result in one line: **1.26.71.1 downloads and the MoltenVK
graphics set loads, but no build of the core starts the game**, because three of its libraries are wrapped by
Google Play's PairIP protection.

Scratch paths are shortened to `<scratch>`, bmac's Application Support folder to `<data dir>`. No sign-in was made
in the game, nothing was run from the upstream launcher app, and no prebuilt binary other than the `mvk-angle`
copy below was used. Experiments changed scratch copies only; nothing here is committed to bmac-core.

## The download

`bmac versions remote --all` lists 1.27.0.22 and 1.27.0.20 as betas and **1.26.71.1** (version code 972607101) as
the newest release. `bmac versions check 1.26.71.1` answered `licensed: yes, 1 base + 11 splits, 1065.0 MB`, and
`bmac versions download 1.26.71.1` wrote `<data dir>/versions/1.26.71.1` in 130 s with no terms prompt.

| | |
|---|---|
| Files downloaded | 12 (1 base, 11 splits), 1065.0 MB |
| Folder on disk | 1.2 GB: `AndroidManifest.xml` (28,300 bytes), `assets/`, `lib/arm64-v8a/` |
| Manifest kept | Yes. The client reads `Minecraft Version Code: 972607101` and `Game version: 1.26.71.1` from it, which is what switches on its 1.26.10+ graphics path ([client-cli.md](client-cli.md), "Graphics libraries for game 1.26.10+") |
| Libraries | `libminecraftpe.so` (340 MB), `libPlayFabMultiplayer.so`, `libmaesdk.so`, `libpairipcore.so`, `libHttpClient.Android.so`, `libMallocRedirect.so`, `libMediaDecoders_Android.so`, `libconscrypt_jni.so`, `libfmod.so`, `libc++_shared.so` |

1.21.72.01 has four libraries and no `libpairipcore.so`. No change to bmac's extraction is needed for the layout.

The first attempt failed with `not signed in`: the account had been stored by a build from before T-028, as ten
Keychain items, one per value, which builds since T-028 never read. Nasir signed in again in the app. The ten old
items are still in the login keychain (ADR-010, follow-ups).

## The MoltenVK set

Copied, as Nasir allowed on 2026-12-18, from the installed upstream launcher app (`CFBundleVersion` 0.2.565,
`Contents/Frameworks/mvk-angle/`) to `<scratch>/<variant>/Frameworks/mvk-angle/`, next to a `bin/` folder holding
the client, so the client finds it at `../Frameworks/mvk-angle`.

| File | Size | sha256 |
|---|---|---|
| `libEGL.dylib` | 239,664 | `790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e` |
| `libGLESv2.dylib` | 15,264,800 | `0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92` |
| `libMoltenVK.dylib` | 10,646,416 | `6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487` |
| `MoltenVK_icd.json` | 179 | `578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466` |

All three libraries are universal (x86_64, arm64). `libGLESv2.dylib` reports `2.1.44625 git hash: f32fc54c74d9`;
`libEGL.dylib` is signed `Developer ID Application: Microsoft Corporation (UBF8T346G9)` with the hardened runtime.
`libMoltenVK.dylib` has the install name `@rpath/libMoltenVK.dylib`, and the ICD file names it as
`./libMoltenVK.dylib`. These match ADR-001's reading of the `mvk-angle-exp1` release.

With the folder in place the client needs no graphics environment variable: it sets `ANGLE_DEFAULT_PLATFORM` and
`VK_ICD_FILENAMES` itself, and switches `graphics_mode` away from Vibrant Visuals. Every run logged:

```
Warn  [Launcher] Vibrant Visuals via MoltenVK are not supported yet and causing rendering issues, disabling this graphics mode!
[mvk-info] MoltenVK version 1.4.1, supporting Vulkan version 1.4.334.
[mvk-info] Created VkInstance for Vulkan version 1.1.334, as requested by app, with the following 7 Vulkan extensions enabled:
[mvk-info] Created VkDevice to run on GPU Apple M2 Max with the following 37 Vulkan extensions enabled:
[mvk-info] Created 3 swapchain images with size (2560, 1440) and contents scale 2.0 in layer (null) on screen Built-in Retina Display.
```

So ANGLE's Vulkan backend comes up on MoltenVK and a window with a swapchain exists. The client prints its
`[GL] Version` line only after the game library is loaded, which never happened, so **no `OpenGL ES 3.1` line was
obtained** and the unsupported-device check (ADR-009) could not be made.

## Launch command

The same for every run, from `$HOME`, with fresh folders per run:

```sh
BMAC_GAME_DIR="$HOME/Library/Application Support/bmac/versions/1.26.71.1"
XDG_DATA_HOME="<run>/xdg-data" XDG_CACHE_HOME="<run>/xdg-cache" \
  "<scratch>/<variant>/bin/mcpelauncher-client" -dg "$BMAC_GAME_DIR" -dd "<run>/data" -dc "<run>/cache" \
  -ww 1280 -wh 720 > "<run>/launch.log" 2>&1 &
```

No `DYLD_LIBRARY_PATH` and no `ANGLE_DEFAULT_PLATFORM`, unlike S-8. Some runs added `-fes -df` to go straight to
OpenGL ES with the Android FMOD; that changes which attempt fails, not the result.

## Builds tried

| Variant | Source | Result |
|---|---|---|
| `pinned` | bmac-core `fb58aa2` (S-8's build; log line `client 7890498 / manifest fb58aa2`) | Three load attempts, then `Failed to load Minecraft library, please reinstall or wait for an update to support the new release`. The last attempt stops on `cannot locate symbol "pthread_sigmask"` |
| `bedrock` | bedrock-mc `ecc69c3` (S-1's build; `client 7834737 / manifest ecc69c3`) | `Signal 10 received` in `soinfo::call_constructors` |
| `up` | upstream manifest `fb58aa2` with three submodules moved to their `master` heads: mcpelauncher-core `5ef097d`, libc-shim `72cb73d`, mcpelauncher-client `61d957e` (`client 61d957e / manifest fb58aa2`). Built in scratch with the core-build.md flags: configure 101 s, build 37 s, 457 steps, 63 warnings | Same `Signal 10` |
| `up-fix` | `up` plus the one-line linker change below | Past the first fault; then hangs at 100% CPU in a constructor of `libPlayFabMultiplayer.so` |
| `up-fix` with upstream's compatibility mod built from source | see "Upstream's compatibility mod" | Mod loads, does nothing for this version; same hang |

What separates `pinned` from `up`: libc-shim `72cb73d` ("fix some libc issues") adds `pthread_sigmask`;
mcpelauncher-core `709f9b0` and `5ef097d` add a 1.26.70 start-up workaround (on macOS arm64, a fault handler that
recognises one crash pattern and repairs it); mcpelauncher-client `61d957e` is a small update. Upstream has no
manifest commit newer than `fb58aa2` (`ng`, tags v1.8.7 and v1.8.8), so "upstream master" means those three
submodule heads.

Every attempt also logs two expected failures first: desktop GL (`cannot locate symbol "glBindRenderbuffer"`), then
the host FMOD (`cannot locate symbol "_ZN4FMOD6System10getVersionEPjS1_"`: the `libfmod.dylib` in
mcpelauncher-mac-bin is older than this game expects), after which the client uses the Android FMOD.

## Blocker 1: the linker maps an executable segment as data

Found with lldb on `up`: `EXC_BAD_ACCESS (code=2)` with the program counter at `libPlayFabMultiplayer.so` +
`0x424000`, inside a region lldb reports as `rw-`.

- `libPlayFabMultiplayer.so` has seven load segments. After its normal code and data come four small ones added by
  the protection: 16 bytes of data at `0x420000`, 4 KiB of code at `0x424000` (the library's `DT_INIT`), read-only
  data at `0x428000` and a second dynamic section at `0x42c000`. `libminecraftpe.so` and `libmaesdk.so` have the
  same shape.
- On macOS arm64 the core's Android linker (mcpelauncher-linker, submodule `bionic` at `081b55b1`,
  `linker/linker_phdr.cpp`, in `ElfReader::LoadSegments`) reserves one executable region for the library, then
  replaces the 16 KiB pages under each writable segment with plain read-write memory. The end of that range is
  rounded up by a whole extra 16 KiB page even when it is already on a page boundary.
- Linker log for this library (`MCPELAUNCHER_LINKER_VERBOSITY=2`): the 16-byte segment at load address
  `0x132423000` is remapped as `0x132420000` plus `0x8000`, which covers the code segment at `0x132427000`.

Rounding the end up to the next 16 KiB boundary, without the extra page, fixes it: one line, in the nested
submodule `mcpelauncher-linker/bionic` (repo minecraft-linux/android_bionic). With it the `DT_INIT` code runs.
Libraries without code after their data segments, which is every library of 1.21.72.01, are not affected by the
change; that was not re-tested by launching 1.21.72.01.

## Blocker 2: PairIP-protected libraries

`libpairipcore.so` is Google Play's PairIP runtime ("automatic integrity protection"). It exports `ExecuteProgram`,
`JNI_OnLoad` and `JNI_OnUnload`. Three game libraries are wrapped by it:

| Library | PLT slots | Relocations the file declares for them | `DT_INIT` stub |
|---|---|---|---|
| `libPlayFabMultiplayer.so` | 176 | 42 | yes |
| `libmaesdk.so` | 6,383 | 6,195 | yes |
| `libminecraftpe.so` | 47,427 | all | yes |
| `libHttpClient.Android.so`, `libfmod.so` | 145, 819 | all | no |

Each wrapped library's `DT_INIT` is a short stub that calls `ExecuteProgram` with a block of bytes stored after the
stub and the library's own load address. The imports missing from the relocation table are left for that program
to fill in. Under the core it does not: after the stub returned, the import table of `libPlayFabMultiplayer.so`
still held the unrelocated value `0x404910` (the start of its `.plt`) in the undeclared slots. Its first
constructor then calls through one of them:

```
EXC_BAD_ACCESS (code=1, address=0x404910), return address libPlayFabMultiplayer.so + 0x3ff958
```

On `up-fix` this does not end the process: the core's new fault handler searches for its 1.26.70 pattern, returns,
and the same fault repeats, so the client sits at 100% CPU with an empty window (`sample` shows
`CrashHandler::handle_fault` under `soinfo::call_constructors`).

Why `ExecuteProgram` leaves the slots empty was not investigated. `libpairipcore.so` imports, among others,
`dl_iterate_phdr`, `dlopen`, `dlsym`, `opendir`, `readdir`, `stat`, `getauxval`, `syscall`,
`__system_property_get` and `__system_property_foreach`. Finding out means reverse-engineering Google's
protection, which is a question for Nasir first (ADR-010).

Upstream knows the fault: mcpelauncher-manifest issues 2007 (macOS arm64, 1.26.45.1) and 2170 (x86_64, 1.26.62.1
and 1.26.70.24) report the same address and return offset, and both are open (read 2026-12-18). A comment on 2007
traces it back to 1.26.33.1.

## Upstream's compatibility mod

Upstream's answer is not in the core. It is a separate mod, github.com/minecraft-linux/mcpelauncher-updates
("ARM64 DRM module" in its own pull request). Read at `main` `72ea6fd` (2026-04-04) and at the open pull request 4,
head `145560d` (2026-09-06). Only source was read and built; no release archive was downloaded.

| | |
|---|---|
| Licence | MIT (`LICENSE`, Christopher Homberger, 2026). Vendored: `Google-Play-API` (its own `LICENSE` file) and protobuf 3.21.12 |
| What the README says | "1.21.130 - 26.10"; put the PlayFab release v1.8.4 inside `patches/`; "Do not use it for piracy!"; "Source Code contains less code than the releases"; "Untested" |
| Releases | Prebuilt zips per ABI; latest `v26.40.1` (2026-07-11), titled as testing only, up to 26.40.30. `mcpelauncher-updates-arm64-release.zip` is 10,398,840 bytes |
| Source size | Three files, 878 lines |

### How the client loads it

It is an Android shared library, `libmcpelauncher-updates.so`, built with the Android NDK. The client loads every
library in `<data dir>/mods/` (and `-m` folders) through its own linker and calls the mod's `mod_preinit`, then
`mod_init`, and its `JNI_OnLoad` (mcpelauncher-core `src/mod_loader.cpp`). The mod talks back through a fake
library the core provides, `libmcpelauncher_mod.so`, using `mcpelauncher_relocate`,
`mcpelauncher_package_version_code`, `mcpelauncher_unload_library`, `jnivm_register_method` and
`mcpelauncher_request_google_credentials` (mcpelauncher-core `src/minecraft_utils.cpp`). The upstream UI offers the
mod from a mod list it downloads; bmac has no such step.

### What the public source does

1. **For every game version:** replaces `__strlcpy_chk` in the compat libc, and wraps `__emutls_get_address` of the
   game's `libc++_shared.so` to repair a corrupted alignment value.
2. **PlayFab swap, version codes 1.21.130 to 1.26.02.x only** (`main`; the pull request widens it to 1.26.45.x):
   opens `patches/libPlayFabMultiplayer.so` from the mod's own folder before the game loads. That file is
   Microsoft's public, unprotected build with ordinary relocations, so the game's dependency on that library name
   is met by it and the wrapped copy in the game folder is never used. The mod then loads and unloads `libfmod.so`.
3. **For 1.26.0.x to 1.26.02.x** (to 1.26.45.x in the pull request): copies every `.so` from
   `patches/v1.26.0.2/arm64-v8a/` in the mod's folder **into the game's library folder**, renaming a differing
   original to `.bck`. This is how a wrapped library is exchanged for an older unwrapped one.
4. **PairIP bridge** (in `JNI_OnLoad`): registers its own handler for the Java method `com.pairip.VMRunner.invoke`,
   then opens `libpairipcore.so` and calls its `JNI_OnLoad`. The pull request adds a build option that skips this
   on hosts that are not Android, saying that re-entering PairIP there "can trip its platform-integrity signal
   path".
5. **"Validation"** (`src/validation.hpp`, compiled in by default), which is also where step 3's files come from.
   It hooks the game's `JNI_OnLoad` and, unless a marker file `mcpelauncher-updates-oss.pass` already exists in
   the data folder:
   - asks the client for the user's **Google account e-mail and token** through
     `mcpelauncher_request_google_credentials`. The core answers by starting the launcher UI executable with
     `--request-google-credentials --mod <path of the mod>` and reading its output;
   - with that token, through the vendored Google-Play-API, performs a **device check-in**, fetches user settings
     and the table of contents, **uploads a device configuration**, and **accepts Google Play's terms of service
     on the user's behalf** when Google asks (with marketing e-mails declined);
   - asks Google Play for the details of `com.mojang.minecraftpe` and for the **delivery of version code
     972600002 (1.26.0.2)**, then reads `libmaesdk.so` out of that version's native-library split with ranged
     requests, using the download cookie, into `patches/v1.26.0.2/arm64-v8a/`;
   - writes the marker file and applies steps 1 to 3.

   All of these requests go to Google's check-in and Play endpoints, sent through the game's own HTTP client class;
   no other host appears in the source. The account token and device data therefore go to Google only, but: the
   terms are accepted without asking, which bmac never does (STATUS.md, M3a decisions); a build without `NDEBUG`
   prints the e-mail and the token to standard output; and the login cache file is written into the data folder.

### What it does not do

- Nothing in the public source runs, emulates or repairs `ExecuteProgram`. The mod's approach is to **replace**
  wrapped libraries with unwrapped ones, not to make PairIP work.
- Nothing covers 1.26.71.1. Its version code is outside both windows (`main` ends at 1.26.02.x, the pull request at
  1.26.45.x), so for this version only step 1 and, unless built out, steps 4 and 5 run.
- The releases claim more (to 1.26.40.30) than `main` does (to 1.26.02.x), and the README says the source is
  incomplete. What the released binaries add is not known and was not examined.
- `libminecraftpe.so` itself is wrapped in 1.26.71.1. Its imports are all declared, but its `DT_INIT` still runs
  `ExecuteProgram`; whether that program must succeed for the game to work is not known.

### Build from source and trial

The pull request branch builds here with the installed Android NDK 27.1.12297006 (host `protoc` 15 s, the mod
17 s), with validation and the PairIP bridge compiled out, giving a 1,850,576-byte `libmcpelauncher-updates.so`.
Placed in `<run>/data/mods/` with the `up-fix` client, it loads (`[ModLoader] Loaded 1 mods`) and the run ends in
the same hang, as the version window predicts. No `patches/` folder was provided.

Going further needs Microsoft's PlayFab library, which was not downloaded: github.com/PlayFab/PlayFabMultiplayer
(MIT) release v1.8.4, asset `Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip`, 19,678,352 bytes (the
mod's `Makefile` uses v1.9.0 instead, 20,041,591 bytes). It also needs the mod's version window widened locally,
and then meets `libmaesdk.so`, whose 188 undeclared imports the mod only handles by the Google Play route in
step 5.

## Not checked

- `OpenGL ES 3.1`, the main menu, the unsupported-device notice and a world on any 1.26.x version.
- Whether a release between 1.26.10 and 1.26.70 starts with the core alone. The bedrock-mc commit message names
  1.26.70.3; its README names the compatibility mod for 1.26.60.4 on Linux.
- Whether the linker change is safe for every older version.
- What the released mod binaries contain.
