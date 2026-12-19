# Building and starting bmac-core on macOS arm64

How to build the engine and point it at ANGLE, measured in spike S-1 on 2026-12-17 (Apple M2 Max, macOS 27.2.1,
Xcode 27.0, Apple clang 21.0.0, Homebrew 7.0.21). Measurements, the base comparison and the reasons are in
[ADR-001](../decisions/ADR-001-core-base.md). Flags and environment of the client itself are in
[client-cli.md](client-cli.md).

## Pin

| | |
|---|---|
| Repo | github.com/Riftal-Games/bmac-core, a fork of minecraft-linux/mcpelauncher-manifest, default branch `ng` |
| Commit | `78b6289f2ca0a874417d05eba6c246aba59ffd06` (`core.lock`), on bmac-core's branch `task/T-053` |
| Upstream base | `fb58aa2dbd966573844fc3fe53dadcddb6719009`, the head of `ng`; what the pin adds is in [patches.md](patches.md) |

## Clone

```sh
git clone https://github.com/Riftal-Games/bmac-core "$SRC"
git -C "$SRC" checkout 78b6289f2ca0a874417d05eba6c246aba59ffd06
git -C "$SRC" submodule update --init --recursive
```

`.gitmodules` names Riftal-Games repositories by absolute URL, and so does the linker's for its nested `bionic`
and `core`, so nothing is rewritten after the clone and no other GitHub owner is contacted ("Engine repositories"
below). bmac's changes are commits in those repositories; there is no patch step.

A full recursive clone took 3 min 11 s in S-1 (from the upstream repositories).

## Dependencies

Homebrew: `cmake` (4.3.1 measured), `ninja` (1.13.2), `openssl@3` (3.6.1). Nothing else is needed:

- No Qt with the flags below.
- `openssl@1.1`, which the old upstream docs list, is no longer in Homebrew.
- `libpng` is only looked up on Linux (`mcpelauncher-core/CMakeLists.txt:5-7`); `libzip` is not linked.
- If Homebrew `libusb` is installed, SDL3 finds it and loads it at run time. `-DSDL_HIDAPI_LIBUSB=OFF` would avoid that;
  not measured.

Downloaded by the build, without checksums: nlohmann/json 3.7.3 and the GLFW fork
(`minecraft-linux/glfw` `446707b4`) at configure time, curl 8.21.0 from curl.se at build time, and
`gamecontrollerdb.txt` only when the default `all` target is built. These are not submodules, so T-053 left them
where they are: the GLFW archive still comes from the upstream owner.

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
    Frameworks/mvk-angle          looked for by the client for game 1.26.10+; not fetched by the script (ADR-001)
```

`bmac launch` makes `build/Frameworks/mvk-angle` a link to `<data dir>/launch-files/mvk-angle` when nothing is
there, and points it there again when it is a link to another folder. A real folder there is left as it is. The
client resolves its own path before it looks for `../Frameworks/mvk-angle`, so the link works through the helper
bundle too.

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

## Engine repositories

Every submodule bmac-core checks out, nested ones included, comes from github.com/Riftal-Games (T-053). bmac
maintains these; no submodule is fetched from the upstream owners and no pull requests go back. Configuring the
build still downloads the GLFW archive from minecraft-linux ("Dependencies").

- **copy**: a standalone repository with upstream's branches, tags and history (`refs/heads/*` and `refs/tags/*`;
  pull-request refs and other hidden refs are not copied).
- **fork**: a GitHub fork. Upstream has no licence file for these, so they stay inside GitHub's fork network, which
  GitHub's terms cover; their README says that upstream states no licence.
- **new**: a repository without upstream history; see "mcpelauncher-mac-bin" below.

Names carry the `engine-` prefix where the bare name would be unclear in an organisation that holds other
projects. The default branch is upstream's, or `bmac` where bmac carries changes (patches.md). The licence column
is what each repository's own files say; it decides nothing (ADR-005).

| Submodule path | Upstream | Riftal-Games repository | Kind | Default branch | Licence as stated |
|---|---|---|---|---|---|
| `android-support-headers` | minecraft-linux/android-support-headers | android-support-headers | fork | `master` | No licence file upstream; 13 headers carry Apache-2.0 notices |
| `arg-parser` | minecraft-linux/arg-parser | engine-arg-parser | copy | `master` | Unlicense |
| `axml-parser` | MCMrARM/axml-parser | axml-parser | copy | `master` | MIT |
| `base64` | minecraft-linux/base64 | engine-base64 | copy | `master` | Unlicense |
| `cll-telemetry` | minecraft-linux/cll-telemetry | cll-telemetry | copy | `master` | MIT |
| `daemon-utils` | minecraft-linux/daemon-utils | engine-daemon-utils | copy | `master` | MIT |
| `eglut` | minecraft-linux/eglut | engine-eglut | copy | `master` | MIT |
| `epoll-shim` | minecraft-linux/epoll-shim | engine-epoll-shim | copy | `master` | MIT |
| `file-picker` | minecraft-linux/file-picker | engine-file-picker | copy | `master` | MIT |
| `file-util` | minecraft-linux/file-util | engine-file-util | copy | `master` | Unlicense |
| `game-window` | minecraft-linux/game-window | game-window | copy | `master` | MIT |
| `imgui` | ocornut/imgui | engine-imgui | copy | `master` | MIT |
| `libc-shim` | minecraft-linux/libc-shim | libc-shim | fork | `bmac` | No licence file upstream; some files carry Apache-2.0 or BSD notices |
| `libjnivm` | ChristopherHX/libjnivm | libjnivm | copy | `main` | MIT |
| `linux-gamepad` | MCMrARM/linux-gamepad | engine-linux-gamepad | copy | `master` | MIT |
| `logger` | minecraft-linux/logger | engine-logger | copy | `master` | Unlicense |
| `mcpelauncher-apkinfo` | minecraft-linux/mcpelauncher-apkinfo | mcpelauncher-apkinfo | copy | `master` | MIT |
| `mcpelauncher-client` | minecraft-linux/mcpelauncher-client | mcpelauncher-client | fork | `bmac` | No licence file upstream |
| `mcpelauncher-common` | minecraft-linux/mcpelauncher-common | mcpelauncher-common | fork | `master` | No licence file upstream |
| `mcpelauncher-core` | minecraft-linux/mcpelauncher-core | mcpelauncher-core | fork | `bmac` | No licence file upstream |
| `mcpelauncher-errorwindow` | minecraft-linux/mcpelauncher-errorwindow | mcpelauncher-errorwindow | fork | `master` | No licence file upstream |
| `mcpelauncher-linker` | minecraft-linux/mcpelauncher-linker | mcpelauncher-linker | copy | `bmac` | MIT |
| `mcpelauncher-linker/bionic` | minecraft-linux/android_bionic | android_bionic | copy | `bmac` | No licence file at the root; stated per directory (`libc/NOTICE`, `libc/MODULE_LICENSE_BSD`) |
| `mcpelauncher-linker/core` | minecraft-linux/android_core | android_core | copy | `main` | Apache-2.0 (`NOTICE`, `MODULE_LICENSE_APACHE2`) |
| `mcpelauncher-mac-bin` | minecraft-linux/mcpelauncher-mac-bin | mcpelauncher-mac-bin | new | `main` | No licence file upstream; prebuilt files, see below |
| `mcpelauncher-webview` | freundTech/mcpelauncher-webview | mcpelauncher-webview | fork | `master` | No licence file upstream |
| `minecraft-imported-symbols` | minecraft-linux/minecraft-imported-symbols | minecraft-imported-symbols | fork | `master` | No licence file upstream |
| `msa-daemon-client` | minecraft-linux/msa-daemon-client | msa-daemon-client | copy | `master` | MIT |
| `osx-elf-header` | minecraft-linux/osx-elf-header | osx-elf-header | fork | `master` | No licence file upstream; `include/elf.h` carries an LGPL-2.1-or-later notice |
| `properties-parser` | minecraft-linux/properties-parser | engine-properties-parser | copy | `master` | Unlicense |
| `sdl3` | libsdl-org/SDL | engine-SDL | copy | `main` | Zlib |
| `simple-ipc` | MCMrARM/simple-ipc | engine-simple-ipc | copy | `master` | MIT |

Not taken: `mcpelauncher-linux-bin` (minecraft-linux/mcpelauncher-linux-bin). It is used on Linux only and its
history holds FMOD binaries, so bmac-core drops the submodule.

### mcpelauncher-mac-bin

Riftal-Games/mcpelauncher-mac-bin (pinned at `8ed0b07`) holds the `lib/` tree of upstream's `24794e3` without
`lib/native/*/libfmod.dylib`. Its `README.md` replaces upstream's, with upstream's text kept at the end. FMOD is proprietary and bmac does not redistribute it (ADR-005 question 5); upstream's
history is not carried because it holds FMOD binaries too. Without the host library the client logs
`Failed to load host libfmod` and uses the game's own Android FMOD through SDL3 audio.

The files it does hold are prebuilt, and none is a game file. Their licences are open notes for ADR-005, not
decisions; upstream's repository has no licence file.

| File | SHA-256 (first 16) | Where upstream says it comes from | Open note |
|---|---|---|---|
| `lib/arm64-v8a/libc.so` | `c3404d40f6a075bc` | Built from minecraft-linux/llvm-project, target `c` (`lib/arm64-v8a/README.md`) | No commit named for the build; that project is Apache-2.0 WITH LLVM-exception (licenses.md) |
| `lib/arm64-v8a/liblog.so` | `cef907031f160c8c` | ChristopherHX/mcpelauncher-updates, branch `m1-support-liblog` | MIT per licenses.md; no commit named |
| `lib/arm64-v8a/libjnivmsupport.so` | `92a1343c13e992ac` | ChristopherHX/mcpelauncher-updates, branch `m1-support-libjnivm` | MIT per licenses.md; no commit named |
| `lib/arm64-v8a/libsqliteX.so` | `0c6c5740bb3769f6` | "sqlite Version 3.50.4 (2025-07-30) libs from https://sqlite.org" (`README.md`) | SQLite is public domain; the Android JNI wrapper's licence is not stated |
| `lib/x86/libsqliteX.so` | `5657f7c1693216ae` | as above | as above; not used on arm64 |
| `lib/x86_64/libsqliteX.so` | `e6e3bf46904fe5b5` | as above | as above; not used on arm64 |

### What the copies leave out

- Tags `v1.84.1` and `v1.84b` of engine-imgui and `release-2.0.4` of engine-SDL. The pushing machine's pre-push
  hook rejects unsigned commits that are on no remote-tracking branch. It refused these three tags (the imgui
  commit is on no branch; the SDL one is on `main` and was refused all the same), and they were not forced.
- Pull-request refs, and SDL's `refs/import/*` and `refs/replace/*`.
- GitHub Actions is switched off in every one of these repositories, so upstream's workflows do not run in
  Riftal-Games.
- bmac-core's `CMakeLists.txt` still names `mcpelauncher-linux-bin` in its branch for platforms other than macOS,
  so a Linux build of this pin has no support libraries to find. bmac builds for macOS only.
