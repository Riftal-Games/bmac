# Building and starting bmac-core on macOS arm64

How to build the engine and point it at ANGLE, measured in spike S-1 on 2026-12-17 (Apple M2 Max, macOS 27.2.1,
Xcode 27.0, Apple clang 21.0.0, Homebrew 7.0.21). Measurements, the base comparison and the reasons are in
[ADR-001](../decisions/ADR-001-core-base.md). Flags and environment of the client itself are in
[client-cli.md](client-cli.md).

## Pin

| | |
|---|---|
| Repo | github.com/Riftal-Games/bmac-core, a fork of minecraft-linux/mcpelauncher-manifest, default branch `ng` |
| Commit | `47d4314cd01ae611750c0fb9cc96a998262c6045` (`core.lock`), on bmac-core's branch `task/T-051` |
| Upstream base | `fb58aa2dbd966573844fc3fe53dadcddb6719009`, the head of `ng`; what the pin adds is in [patches.md](patches.md) |

## Clone

```sh
git clone https://github.com/Riftal-Games/bmac-core "$SRC"
git -C "$SRC" checkout 47d4314cd01ae611750c0fb9cc96a998262c6045
"$SRC/bmac-prepare.sh"
```

`bmac-prepare.sh` is bmac-core's own script. It does two things, and running it again changes nothing:

- **Submodules.** `.gitmodules` uses upstream's relative URLs for 22 of its 31 submodules (`url = ../logger.git` and so
  on). Git resolves them against the remote the manifest was cloned from, so a clone of the fork asks for
  `Riftal-Games/logger.git`, which does not exist, and a plain `git submodule update` fails. The script points
  `../x` at `minecraft-linux/x` and `../../owner/x` at `owner/x` after `init`, then updates recursively. The nested
  `mcpelauncher-linker/bionic` and `mcpelauncher-linker/core` then resolve against minecraft-linux.
- **Patches.** It applies each `patches/<submodule path>/*.patch` inside that submodule, in name order, and skips one
  that is already applied. The patched submodules therefore show as modified in `git status`.

A full recursive clone took 3 min 11 s in S-1 (from the upstream repo); `bmac-prepare.sh` took 1 min 52 s in T-050.

## Dependencies

Homebrew: `cmake` (4.3.1 measured), `ninja` (1.13.2), `openssl@3` (3.6.1). Nothing else is needed:

- No Qt with the flags below.
- `openssl@1.1`, which the old upstream docs list, is no longer in Homebrew.
- `libpng` is only looked up on Linux (`mcpelauncher-core/CMakeLists.txt:5-7`); `libzip` is not linked.
- If Homebrew `libusb` is installed, SDL3 finds it and loads it at run time. `-DSDL_HIDAPI_LIBUSB=OFF` would avoid that;
  not measured.

Downloaded by the build, without checksums: nlohmann/json 3.7.3 and the GLFW fork
(`minecraft-linux/glfw` `446707b4`) at configure time, curl 8.21.0 from curl.se at build time, and
`gamecontrollerdb.txt` only when the default `all` target is built.

## Configure and build

The same flags as `scripts/fetch-core.sh`:

```sh
cmake -S "$SRC" -B "$BUILD" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DCMAKE_OSX_ARCHITECTURES=arm64 \
  -DBUILD_UI=OFF -DBUILD_WEBVIEW=OFF -DENABLE_QT_ERROR_UI=OFF \
  -DMSA_DAEMON_PATH=. -DXAL_WEBVIEW_QT_PATH=. \
  -DUSE_OWN_CURL=ON \
  -DOPENSSL_ROOT_DIR="$(brew --prefix openssl@3)"
ninja -C "$BUILD" mcpelauncher-client
```

S-1: configure 102 s (mostly the GitHub downloads, about 3.7 KB/s that day), build 36 s, 457 steps.
The last build line is `[457/457] Linking CXX executable mcpelauncher-client/mcpelauncher-client`.

Output: `$BUILD/mcpelauncher-client/mcpelauncher-client`, Mach-O arm64. It links Homebrew `libssl.3.dylib` and
`libcrypto.3.dylib` by absolute path and has no `LC_RPATH`. `ENABLE_DEV_PATHS` stays at its default ON, so a client
run from the build folder finds `libc.so`, `liblog.so` and the other launcher data files in the source tree's
`mcpelauncher-mac-bin` (client-cli.md, "Launcher data files").

## Install layout

`scripts/fetch-core.sh` prints the cache folder for the pinned commit,
`${BMAC_CORE_CACHE:-~/Library/Caches/bmac/core}/<commit>`. There is no separate install step; the build folder is
the install:

```text
<commit>/
  .built                          written once the engine build finished
  src/                            bmac-core and its submodules
  build/
    mcpelauncher-client/
      mcpelauncher-client         the client
      mcpelauncher-webview        bmac's sign-in window, from crates/signin-window
    Frameworks/mvk-angle/         looked for by the client for game 1.26.10+; not fetched by the script (ADR-001)
```

The engine is built once per commit. The sign-in window is built from the launcher workspace on every run, also on
a cache hit, and copied in only when it differs (xbox-sign-in.md, "bmac's helper"). `bmac game-bundle --client
<cache>/build/mcpelauncher-client/mcpelauncher-client` refuses a client that has no `mcpelauncher-webview` beside it.

## ANGLE

The client opens its window through the GLFW fork, which loads EGL with `dlopen("libEGL.dylib")`, a bare name
(`src/egl_context.c:361-365` of the GLFW fork). dyld then searches `$DYLD_LIBRARY_PATH`, the executable's `LC_RPATH`s,
the working directory, then fallbacks (`man dlopen`, SEARCHING). The build above has no rpath, so either:

- set `DYLD_LIBRARY_PATH` to the folder that holds `libEGL.dylib` and `libGLESv2.dylib` (dev only: ignored under the
  hardened runtime), or
- add an rpath to the binary, as the upstream app does: `install_name_tool -add_rpath @loader_path/../Frameworks`.

On macOS the client starts in desktop GL ("glcorepatch") and switches to OpenGL ES through ANGLE when the game library
does not load that way, which is the case for RenderDragon versions such as 1.21.x (`main.cpp:508-510`). `-fes` goes
to ES directly. `ANGLE_DEFAULT_PLATFORM=metal` or `gl` picks the ANGLE backend; the upstream UI sets one of them from
the profile.

### ANGLE for game 1.19.70 to 1.21.73 (Metal, ES 3.0)

Source: minecraft-linux/angle branch `metal-freeze`, commit `c7068f790980b7f6d2975c7a22c6018997dd3e09`, built by
macos-builder `.github/workflows/m1.yml` with `angle_enable_metal=true angle_enable_vulkan=false`. The installed upstream
app carries this build as the arm64 slice of the universal `Contents/Frameworks/libEGL.dylib` and `libGLESv2.dylib`.

For S-8 Nasir allows copying those two files into a scratch folder (never into a repo, and nothing is run from the app):

```sh
FW="/Applications/Minecraft Bedrock Launcher.app/Contents/Frameworks"
mkdir -p "$ANGLE_DIR"
cp "$FW/libEGL.dylib" "$FW/libGLESv2.dylib" "$ANGLE_DIR/"
lipo -info "$ANGLE_DIR/libEGL.dylib" "$ANGLE_DIR/libGLESv2.dylib"
strings -a "$ANGLE_DIR/libGLESv2.dylib" | grep 'git hash'
```

Read in S-1 from the installed app: `lipo` lists `i386 x86_64 arm64` for both, and `strings` prints
`2.1.24882 git hash: c7068f790980` (arm64, `metal-freeze`) and `2.1.14073 git hash: 26930173647b` (the old x86 build).
Their install names are `./libEGL.dylib` and `./libGLESv2.dylib` (`otool -L`).

### ANGLE for game 1.26.10 and later (Vulkan on MoltenVK, ES 3.1)

The client looks for `<client dir>/../Frameworks/mvk-angle/libEGL.dylib` and `MoltenVK_icd.json`, then sets
`ANGLE_DEFAULT_PLATFORM=vulkan` and `VK_ICD_FILENAMES` itself (client-cli.md, "Graphics libraries for game 1.26.10+").
Upstream fills that folder from the prebuilt `mvk-angle.zip` of the minecraft-linux/angle release `mvk-angle-exp1`
(ANGLE from Microsoft Edge, MoltenVK 1.4.1); details in ADR-001. Not needed for a 1.21.x game.

## Start a game

`$BMAC_GAME_DIR` is one extracted game version (client-cli.md, "The game folder"). This is the command S-8 ran on
2026-12-18 to start 1.21.72.01 from bmac's version folder; its log is in ADR-001 ("Launch").

```sh
CLIENT="$BUILD/mcpelauncher-client/mcpelauncher-client"
# Not from inside a game folder: the client would take it as its data dir (client-cli.md, "Working-directory rule").
cd "$HOME"
# The client puts its file_handler socket in the default data dir even with -dd; the XDG variables move that dir
# so nothing is written into upstream's ~/Library/Application Support/mcpelauncher/.
DYLD_LIBRARY_PATH="$ANGLE_DIR" ANGLE_DEFAULT_PLATFORM=metal \
XDG_DATA_HOME="$SCRATCH/xdg-data" XDG_CACHE_HOME="$SCRATCH/xdg-cache" \
  "$CLIENT" -dg "$BMAC_GAME_DIR" -dd "$DATA_DIR" -dc "$CACHE_DIR" -ww 1280 -wh 720 > "$LOG" 2>&1 &
```

Lines to look for: `Game version: ...`, `Loaded Minecraft library`, then `[GL] Vendor`, `[GL] Renderer` and
`[GL] Version` (printed by `imgui_ui.cpp:416-418`). For 1.21.72.01 with the `metal-freeze` ANGLE the version line is
`OpenGL ES 3.0.0 (ANGLE 2.1.24882 git hash: c7068f790980)`. A `Failed to load Minecraft: ... glBindRenderbuffer` error
before `Creating window` is expected: it is the desktop-GL attempt, after which the client switches to ES.
Exit 51 means `libminecraftpe.so` did not load (client-cli.md, "Exit codes").
