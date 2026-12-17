# ADR-001: Engine base for bmac-core

Status: accepted
Date: 2026-12-17
Spike: S-1 (build and measure); S-8 (first terminal launch)

S-1 built and measured both bases. The terminal launch of a game is task S-8 (docs/tasks/S-8-core-first-launch.md),
which adds its results to this ADR. The build how-to is in [docs/upstream/core-build.md](../upstream/core-build.md).
Licence facts are recorded as found and are subject to ADR-005; nothing here concludes on licences.

Scratch paths in pasted output are shortened to `<scratch>`. No game file, APK or sign-in was used. The upstream
launcher app was not run; its bundle was only listed and its libraries read with `otool`, `lipo`, `codesign -dv`
and `strings`.

## Context

bmac starts a GPL core as a child process (CLAUDE.md). Two bases exist:

- **Upstream**: github.com/minecraft-linux/mcpelauncher-manifest, branch `ng`.
- **bedrock-mc**: github.com/bedrock-mc/mcpelauncher-manifest, branch `agent` (the default branch). docs/PLAN.md
  calls it "the bedrock-mc fork"; its README was not verified before this spike.

The question: which one builds on this Mac and starts a game from the terminal, and where its ANGLE and MoltenVK
come from. The game for this spike is 1.21.73 or earlier (Nasir, 2026-12-17), which is inside upstream's macOS arm64
range of 1.19.70 to 1.21.73 (both READMEs, requirements table). ES 3.1 on 1.26.x stays open.

### What the bedrock-mc README says (read 2026-12-17, commit `ecc69c3`)

- The top of the README is upstream's, unchanged: macOS arm64 "Experimental", game 1.19.70 to 1.21.73, and the
  warning that macOS updates are on hold because of the OpenGL ES 3.1 requirement.
- Its own section, "bedrock-mc fork": the fork exists for **mcpelauncher-agent**, an MCP server that drives the client.
  Submodules `mcpelauncher-client`, `game-window` and `libc-shim` point at bedrock-mc forks (branch `agent`); every other
  submodule tracks upstream. Client additions: `--agent-socket`, `--fps-cap`, `--hidden`, an `unfocused_fps_cap` setting,
  a 30 s quit watchdog. libc-shim: monotonic condvar deadlines on macOS. game-window: `hide()`, `isFocused()`.
- macOS build: `scripts/build-macos-client.sh --install` builds only the client and **copies it into an installed
  `Minecraft Bedrock Launcher.app`**; "the UI, webview and frameworks stay as shipped". So the fork has no ANGLE,
  MoltenVK or OpenSSL of its own: it relies on the upstream app bundle for them.
- `scripts/README-release.md` says the same for the released binary (client-v0.1.3): a drop-in replacement for the
  client inside the upstream app, ad-hoc signed with `codesign --force --sign -`. "GPL-3.0" (subject to ADR-005).
- `AGENTS.md`: the scheduled upstream branch-sync workflow was removed and Actions are disabled on the forks on purpose.

### Machine

Apple M2 Max (12 cores), macOS 27.2.1 (26B131), Xcode 27.0 (27A266a), Apple clang 21.0.0 (clang-2100.3.34.2),
CommandLineTools 27.2 SDK (the SDK cmake found). Homebrew 7.0.21.

## Options

Both bases were built the same way so that only the source differs: fresh clone with
`git submodule update --init --recursive`, then the script below.

The flags start from the bedrock-mc script's set (`scripts/build-macos-client.sh` at `ecc69c3`). Dropped from it:

| Dropped | Why it does not matter here |
|---|---|
| `-DENABLE_DEV_PATHS=OFF` | Left at its default ON so a client run from the build tree finds the launcher data files in `mcpelauncher-mac-bin` (docs/upstream/client-cli.md, "Launcher data files"). OFF only matters for an installed or bundled client |
| `-Wl,-rpath,@loader_path/../Frameworks` (in `CMAKE_CXX_FLAGS`) | Only reaches ANGLE inside an app bundle; see "How the client finds them at run time" |
| `-DNDEBUG` (in `CMAKE_CXX_FLAGS`) | `CMAKE_BUILD_TYPE=Release` already sets it: `CMAKE_CXX_FLAGS_RELEASE:STRING=-O3 -DNDEBUG` in both `CMakeCache.txt` files |
| `-DJNI_USE_JNIVM=ON -DBUILD_FAKE_JNI_TESTS=OFF -DBUILD_FAKE_JNI_EXAMPLES=OFF` | No `CMakeLists.txt` or `.cmake` file in either base reads these names (`grep -rl` over both trees finds none) |

Differences from upstream's own arm64 CI build (macos-builder `3b132e6`, `.github/workflows/m1.yml`, "Building
mcpelauncher" step), which runs `cmake` with `-DCMAKE_POLICY_VERSION_MINIMUM=4.0 -DCMAKE_BUILD_TYPE=Release
-DBUILD_UI=OFF -DCMAKE_INSTALL_PREFIX=... -DMSA_DAEMON_PATH=. -DENABLE_DEV_PATHS=OFF -DXAL_WEBVIEW_QT_PATH=.`, its own
OpenSSL through `-DOPENSSL_ROOT_DIR`, and `make install -j4`:

| Here | m1.yml | Effect |
|---|---|---|
| `-G Ninja`, target `mcpelauncher-client` | Make, `make install` (all targets, installs `share/mcpelauncher`) | Only the client is built; no install tree |
| `-DCMAKE_OSX_ARCHITECTURES=arm64` on an arm64 host | Cross-compile: toolchain file with `CMAKE_SYSTEM_PROCESSOR aarch64`, `--target=arm64-apple-darwin` in ASM/C/CXX flags, `CMAKE_CXX_COMPILER_TARGET` | Same target architecture |
| `-DCMAKE_POLICY_VERSION_MINIMUM=3.5` | `4.0` | Not compared; both let CMake 4 accept the old `cmake_minimum_required` lines |
| `-DENABLE_DEV_PATHS` default ON | `OFF` | See the first table |
| `-DBUILD_WEBVIEW=OFF -DENABLE_QT_ERROR_UI=OFF` | not passed | None with `BUILD_UI=OFF`: the webview is added only `if (BUILD_WEBVIEW AND BUILD_UI)` (`CMakeLists.txt:115`) and the error window's Qt part only `if (ENABLE_QT_ERROR_UI AND (BUILD_UI OR NOT DEFINED BUILD_UI))` (`mcpelauncher-errorwindow/CMakeLists.txt:14`) |
| `-DUSE_OWN_CURL=ON` | not passed | None: ON is the default (`CMakeLists.txt`, `option(USE_OWN_CURL ... ON)`) |
| Homebrew `openssl@3` 3.6.1 | OpenSSL 3.2 built from source (job `openssl`) | Different `libcrypto`/`libssl` at link time |

```sh
cmake -S "$src" -B "$build" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DCMAKE_OSX_ARCHITECTURES=arm64 \
  -DBUILD_UI=OFF -DBUILD_WEBVIEW=OFF -DENABLE_QT_ERROR_UI=OFF \
  -DMSA_DAEMON_PATH=. -DXAL_WEBVIEW_QT_PATH=. \
  -DUSE_OWN_CURL=ON \
  -DOPENSSL_ROOT_DIR="$(brew --prefix openssl@3)"
ninja -C "$build" mcpelauncher-client
```

`CMAKE_POLICY_VERSION_MINIMUM` is in both upstream recipes (m1.yml passes 4.0, bedrock-mc 3.5): CMake 4.3 refuses
the `cmake_minimum_required(VERSION 2.6)` and `3.1` lines in several submodules without it. It was not tried without.

Times are wall clock on this machine. Configure is dominated by downloads: it fetches nlohmann/json and the GLFW fork
from GitHub, and GitHub release downloads ran at about 3.7 KB/s during the spike
(`curl` of the 280,969-byte json `include.zip`: 1 min 15 s). The compile itself is under a minute.

### A. Upstream minecraft-linux/mcpelauncher-manifest `ng`

| | |
|---|---|
| Commit | `fb58aa2dbd966573844fc3fe53dadcddb6719009` (head of `ng`, tags `v1.8.7`, `v1.8.8`; same as S-2) |
| Clone + submodules | 3 min 11 s (`git submodule update --init --recursive`) |
| Configure | OK, 102 s (`Configuring done (101.1s)`) |
| Build | OK, 36 s, 457 ninja steps, 63 compiler `warning:` lines, 0 errors |
| Binary | `<build>/mcpelauncher-client/mcpelauncher-client`, Mach-O 64-bit arm64, 9,817,248 bytes |
| Links outside the OS | Homebrew `openssl@3` `libssl.3.dylib` and `libcrypto.3.dylib` (absolute paths); no `LC_RPATH` |
| curl (static, built by `ext/curl.cmake`) | 8.21.0 from `https://curl.se/download/`, OpenSSL backend |
| `-h` | Prints the 19 upstream flags (docs/upstream/client-cli.md) |
| Launch | Not part of S-1; see S-8 |

Configure tail:

```
-- Configuring done (101.1s)
CMake Warning (dev) in mcpelauncher-errorwindow/CMakeLists.txt:
  AUTOGEN: No valid Qt version found for target mcpelauncher-errorwindow.
  AUTOMOC, AUTOUIC and AUTORCC disabled.  Consider adding:

    find_package(Qt<QTVERSION> COMPONENTS Widgets)

  to your CMakeLists.txt file.
This warning is for project developers.  Use -Wno-dev to suppress it.

-- Generating done (0.6s)
-- Build files have been written to: <scratch>/build-upstream
```

Build tail:

```
[452/457] Building CXX object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/__/imgui/imgui_widgets.cpp.o
[453/457] Building C object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/src/glad.c.o
[454/457] Building CXX object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/__/imgui/imgui_draw.cpp.o
[455/457] Building CXX object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/__/imgui/imgui.cpp.o
[456/457] Building CXX object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/src/jni/jni_descriptors.cpp.o
[457/457] Linking CXX executable mcpelauncher-client/mcpelauncher-client
ld: warning: ignoring duplicate libraries: '-lpthread'
```

### B. bedrock-mc/mcpelauncher-manifest `agent`

| | |
|---|---|
| Commit | `ecc69c3c88b93b09d20ec03082eb16a8e19a8c5a` (head of `agent`, "Bump submodules to upstream launcher v1.8.8 (Minecraft 1.26.70.3)"). Tag `client-v0.1.3` is an older commit, `2e4ede32` |
| Clone + submodules | 3 min 53 s |
| Configure | OK, 98 s (`Configuring done (98.8s)`) |
| Build | OK, 42 s, 459 ninja steps, 137 compiler `warning:` lines, 0 errors |
| Binary | `<build>/mcpelauncher-client/mcpelauncher-client`, Mach-O 64-bit arm64, 9,618,176 bytes |
| Links outside the OS | Homebrew `openssl@3` `libcrypto.3.dylib` only (absolute path); no `LC_RPATH` |
| curl (static) | 8.0.1 from `http://curl.haxx.se/download/` (redirects to https), Secure Transport backend, no checksum |
| `-h` | The 19 upstream flags plus `-fps`, `-hw`, `-as` |
| Launch | Not part of S-1; see S-8 |

Configure tail:

```
-- Configuring done (98.8s)
CMake Warning (dev) in mcpelauncher-errorwindow/CMakeLists.txt:
  AUTOGEN: No valid Qt version found for target mcpelauncher-errorwindow.
  AUTOMOC, AUTOUIC and AUTORCC disabled.  Consider adding:

    find_package(Qt<QTVERSION> COMPONENTS Widgets)

  to your CMakeLists.txt file.
This warning is for project developers.  Use -Wno-dev to suppress it.

-- Generating done (0.1s)
-- Build files have been written to: <scratch>/build-bedrock
```

Build tail:

```
[454/459] Building C object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/src/glad.c.o
[455/459] Building CXX object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/src/agent_server.cpp.o
[456/459] Building CXX object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/__/imgui/imgui_draw.cpp.o
[457/459] Building CXX object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/__/imgui/imgui.cpp.o
[458/459] Building CXX object mcpelauncher-client/CMakeFiles/mcpelauncher-client.dir/src/jni/jni_descriptors.cpp.o
[459/459] Linking CXX executable mcpelauncher-client/mcpelauncher-client
ld: warning: ignoring duplicate libraries: '-lpthread'
```

### How the two sources differ

Submodule pins (`git ls-tree HEAD` of each manifest): 25 of 31 are the same. The six that differ:

| Submodule | Upstream `fb58aa2` | bedrock-mc `ecc69c3` | Relation |
|---|---|---|---|
| mcpelauncher-client | minecraft-linux `78904982` | bedrock-mc `7834737b` | Upstream pin is an ancestor; +13 commits: upstream client `master` up to `61d957e` (2026-12-09) merged in, plus agent socket, frame pacing / hidden window, HTTP timeouts and shared handle, quit watchdog, Dock icon, GL query back-off, `MCPELAUNCHER_ANGLE_DIR` |
| game-window | minecraft-linux `d073c2aa` | bedrock-mc `5e46f245` | ancestor; +1 (`hide()`, `isFocused()`) |
| libc-shim | minecraft-linux `ff730325` | bedrock-mc `f7e7de47` | ancestor; +8: Darwin condvar clock, refuse `fork()` on Darwin, 1.26 shim symbols, merge of upstream v1.8.8 |
| mcpelauncher-core | `8ada1e6c` | `d8062599` (upstream repo) | ancestor; +3 (1.26.70.3 start-up fix, malloc hook) |
| mcpelauncher-common | `d25a7e9e` | `c5c88d91` (upstream repo) | not an ancestor; `src/` and `include/` identical (S-2) |
| mcpelauncher-webview | `cbd635c1` | `22413252` | not built (`BUILD_WEBVIEW=OFF`) |

The top-level repos do not share history: upstream `fb58aa2` is not an ancestor of bedrock-mc `ecc69c3`. The two
`CMakeLists.txt` files are identical; `ext/curl.cmake` differs (table rows "curl" above): bedrock-mc keeps the older
curl 8.0.1 over Secure Transport, which needs no `libssl`, while upstream moved to 8.21.0 over OpenSSL.

### Build recipe (both bases)

Homebrew packages that the configure step found and used. **None was installed for this spike**; all were already
present. No package was upgraded or removed.

| Package | Version | Used for |
|---|---|---|
| cmake | 4.3.1 | build |
| ninja | 1.13.2 | build (`-G Ninja`; the upstream CI uses make) |
| openssl@3 | 3.6.1 | `libcrypto` (both), `libssl` (upstream only); linked by absolute Homebrew path |
| pkgconf | 3.0.7 | found by SDL3's configure; optional |
| libusb | 1.0.29 | found by SDL3 (`SDL_HIDAPI_LIBUSB_SHARED=ON`): loaded at run time if present, not linked. Picked up from Homebrew by accident; M1 should pass `-DSDL_HIDAPI_LIBUSB=OFF` so the build does not depend on what is installed |

Not needed:

- **Qt**: not needed. With `BUILD_UI=OFF`, `BUILD_WEBVIEW=OFF` and `ENABLE_QT_ERROR_UI=OFF` nothing calls
  `find_package(Qt5)`; the only Qt trace is the AUTOGEN warning above.
- **openssl@1.1**: Homebrew 7.0.21 has no such formula (`No available formula with the name "openssl@1.1"`).
  openssl@3 3.6.1 was used; upstream's own arm64 CI builds OpenSSL 3.2 from source (m1.yml).
- **libpng**: `mcpelauncher-core/CMakeLists.txt:5-7` calls `find_package(PNG)` only `if (NOT APPLE)`; nothing links it
  on macOS. (docs/upstream/licenses.md lists libpng as linked; that row does not apply to macOS builds.)
- **libzip**: listed by the bedrock-mc build script, but no target links it and `otool -L` does not show it.
- zlib comes from the macOS SDK (`libz.tbd`).

Downloaded during configure and build (no checksums are checked for any of them):

| What | From | When |
|---|---|---|
| nlohmann/json 3.7.3 headers | github.com/nlohmann/json/releases/download/v3.7.3/include.zip | configure |
| GLFW fork | github.com/minecraft-linux/glfw/archive/446707b4d9558cd2ef3024622bad320728b974c2.zip | configure |
| curl source | upstream: curl.se 8.21.0; bedrock-mc: curl.haxx.se 8.0.1 | build |
| gamecontrollerdb.txt | raw.githubusercontent.com gabomdq/SDL_GameControllerDB `master` | only with the default `all` target, not `mcpelauncher-client` |

Submodule SHAs of the chosen base, `git submodule status --recursive` at `fb58aa2` (bedrock-mc differs in the six rows
of the table above):

```
6c4fe11f8a4adaa0260a62cd6d5ed80f603f2933 android-support-headers
ba9f5e2e42fd2070fd7cfe7c10386ffdb544d208 arg-parser
e5d26109797c69d66260097b315446e774bc3639 axml-parser
683817e87a60c4befaef99f3d29589d3e17fc0e2 base64
3f991cb324c80b1f80359058771becacf39835da cll-telemetry
5b1f1bba4b360bba660070f6787af9b67985fae0 daemon-utils
c786200d744d02156ce02f70384784c942bc68bc eglut
88650b21c97a6fffdffdc88545c178a2e690466f epoll-shim
32da109b9e65331ed8931f40642b3fc6af9f7de5 file-picker
47193f42d10f0bb4bfcab021f305acb6f76192a0 file-util
d073c2aace1521ae32d239ca4fc26b97e4b4a27e game-window
a0bfbe4d8f6ddf7f678e6aeac7b1253fe2fc9cda imgui
ff7303254cb7a4e4f3fb11216c9aea35674aee8b libc-shim
f24b98c198fcc5c59a68d1efadd3f5791eb01c2e libjnivm
68d75a74f80a93ec4ff7a96eea0909df28d45330 linux-gamepad
6cd91de7228bb41f29efa6b0da0ec60ccb56397a logger
b2f3760545450783771288144b56b3a2455b66e2 mcpelauncher-apkinfo
78904982c13d7bcec7af4b572b18cac83d930d31 mcpelauncher-client
d25a7e9e97a158c9bdec63947dd65b33d40dcedb mcpelauncher-common
8ada1e6c5dd182d2fafa598f964db7cdc4e18800 mcpelauncher-core
ee3a95d160736c9b62d7b46d105f6f063eb39bd0 mcpelauncher-errorwindow
1ac3ea6c1cf4f73a84d73f0bff510fba94a7d0f2 mcpelauncher-linker
081b55b1f45745b1e6f93c49b3831107542a426d mcpelauncher-linker/bionic
0235714fbf5593df145e8f991f82c5926c2df2df mcpelauncher-linker/core
4eddeb017e0f5e374a29955ad9ccd9e0296f75dc mcpelauncher-linux-bin
24794e34aaf11130022e915d0986e6116877cac4 mcpelauncher-mac-bin
cbd635c191184a9cec847dc67b473268a5222f30 mcpelauncher-webview
05e670dd609195a9bb3f150aaf1a065b84787316 minecraft-imported-symbols
ceb3857508d847cafe77283231634e4ea3c52713 msa-daemon-client
c08b775e59f84f6dec0afc143cac70d1b454116c osx-elf-header
5210d2e139de53fb16146e35e785c92824006a27 properties-parser
483e79bf82fa9cbfcc7f35457c2f92817529d0e9 sdl3
e71fdbdb8650454f04f798f35c8e33a9e1a18a6a simple-ipc
```

## ANGLE and MoltenVK

Neither base builds or ships ANGLE or MoltenVK. Both come from the upstream macOS app bundle.

### How the client finds them at run time

- The client's GL window comes from the GLFW fork (minecraft-linux/glfw `446707b4`). In
  `src/egl_context.c:361-365` it defines `const char * elg_lib = "libEGL.dylib"` and
  `gles_lib = "libGLESv2.dylib"` for Cocoa and `dlopen`s them. The client declares `elg_lib` weak
  (`mcpelauncher-client/src/main.cpp:100` upstream, `:101` bedrock-mc), so GLFW's definition wins and the
  client's assignments below write to it. This answers S-2's open point "the code that consumes `elg_lib`".
- On macOS the client defaults to desktop GL with the "glcorepatch" (`GLCorePatch::mustUseDesktopGL()` returns true,
  `gl_core_patch.cpp:102-104`). When the game library does not load that way ("Old game version or renderdragon",
  `main.cpp:508-510`) it switches to OpenGL ES through EGL, which means ANGLE. 1.21.73 is a RenderDragon version, so it
  takes the ANGLE path; `-fes` forces it from the start.
- **Game below 1.26.10 (this spike's 1.21.73), both bases:** `dlopen("libEGL.dylib")` with a leaf name. Per
  `man dlopen` (SEARCHING), dyld looks in `$DYLD_LIBRARY_PATH`, then the `LC_RPATH`s of the caller and main
  executable, then the working directory (unrestricted processes only), then fallbacks. The upstream app gets there
  with `install_name_tool -add_rpath @loader_path/../Frameworks` on the client (macos-builder `3b132e6`,
  `.github/workflows/main.yml:709`) and `libEGL.dylib`/`libGLESv2.dylib` in `Contents/Frameworks/`. The bedrock-mc script
  adds the same rpath through `-DCMAKE_CXX_FLAGS=... -Wl,-rpath,@loader_path/../Frameworks`. The binaries built here
  have no `LC_RPATH`, so a build-tree launch needs `DYLD_LIBRARY_PATH=<angle dir>` (ignored under the hardened
  runtime) or an rpath added. The backend is ANGLE's choice unless `ANGLE_DEFAULT_PLATFORM` is set; the upstream UI
  sets `metal` or `gl` from the profile (mcpelauncher-ui-qt `62fba0d7`, `gamelauncher.cpp:74-80`).
- **bedrock-mc only, any game version:** `MCPELAUNCHER_ANGLE_DIR=<dir>` sets `elg_lib` to `<dir>/libEGL.dylib` (a full
  path, so no search) and `ANGLE_DEFAULT_PLATFORM` to `MCPELAUNCHER_ANGLE_PLATFORM` or `metal`
  (`mcpelauncher-client/src/main.cpp:259-266`). It does not set `VK_ICD_FILENAMES`.
- **Game 1.26.10 and later, both bases:** `<dir of the client>/../Frameworks/mvk-angle/libEGL.dylib` and
  `MoltenVK_icd.json`, then `ANGLE_DEFAULT_PLATFORM=vulkan` and `VK_ICD_FILENAMES` (S-2, `main.cpp:250-275` upstream).

### Where the binaries come from

| Piece | Source | Version / commit | Evidence |
|---|---|---|---|
| ANGLE for game < 1.26.10, arm64 (`Contents/Frameworks/libEGL.dylib`, `libGLESv2.dylib`) | github.com/minecraft-linux/angle branch `metal-freeze`, built by macos-builder m1.yml job `angle`: depot_tools, `gclient sync`, `gn gen` with `target_cpu="arm64" is_debug=false mac_deployment_target="11.0" angle_enable_metal=true angle_enable_swiftshader=false angle_enable_vulkan=false`, `autoninja libEGL libGLESv2` | `c7068f790980b7f6d2975c7a22c6018997dd3e09` (2025-02-18, "opengl backend fix contentscale updates"), ANGLE 2.1.24882 | `git ls-remote`; macos-builder `3b132e6` m1.yml; `strings` on the installed app's universal `libGLESv2.dylib` prints `2.1.24882 git hash: c7068f790980` |
| Same files, x86_64/i386 slices | Taken from the old v0.12.2 DMG (main.yml job `buildangle`); github.com/minecraft-linux/osx-angle-ci `767ae8cf` (2019) is the GL-backend x86 recipe | ANGLE 2.1.14073, git hash `26930173647b` | `strings` on the same file |
| ANGLE for 1.26.10+ (`mvk-angle/libEGL.dylib`, `libGLESv2.dylib`) | **Prebuilt, not built from source.** github.com/minecraft-linux/angle release `mvk-angle-exp1`, asset `mvk-angle.zip` (9,464,213 bytes, sha256 `0749de0e49e9322228e36bcf1b22109f9b18e4de45072929816c862a950a57e0`, uploaded 2026-03-24). Release notes: "libEGL.dylib from msedge" | ANGLE 2.1.44625, git hash `f32fc54c74d9` (not found in github.com/google/angle). Code signature: `Authority=Developer ID Application: Microsoft Corporation (UBF8T346G9)` | `gh release view`; `strings`, `codesign -dvv` on the installed app's `mvk-angle/` files |
| MoltenVK (`mvk-angle/libMoltenVK.dylib`, `MoltenVK_icd.json`) | Same zip; release notes: "moltenvk from https://github.com/KhronosGroup/MoltenVK/releases/tag/v1.4.1" | MoltenVK 1.4.1; ICD `api_version` 1.4.0, `library_path` `./libMoltenVK.dylib`, `is_portability_driver` true | `strings` prints `1.4.1`; ICD file contents |
| Who puts `mvk-angle/` in the app | macos-builder commit `27a68239` ("Add mvk-angle download and extraction steps"), only on branch `createRelease`, not on the default branch | | `git log --all -S mvk-angle` |

The installed upstream app read for this table reports `CFBundleVersion` 0.2.565. Its `Contents/Frameworks/` also holds
`libcrypto.dylib`, `libssl.dylib` and `libzip.5.dylib`.

Licence facts, subject to ADR-005: the `mvk-angle` ANGLE libraries are Microsoft-signed binaries taken from Microsoft
Edge, with no source commit available; the terms under which they may be redistributed were not found. ANGLE itself
is BSD-3-Clause and MoltenVK Apache-2.0 (docs/upstream/licenses.md).

### Building ANGLE here: not done

Not attempted in S-1. What it would take, read from the recipes above:

- `metal-freeze` (ES 3.0, enough for 1.21.73): depot_tools, `python scripts/bootstrap.py`, `gclient sync` (Chromium
  third-party trees, several GB to fetch at the measured GitHub speed), `gn gen` with the m1.yml args, then
  `autoninja libEGL libGLESv2`. The Metal backend compiles shaders with Xcode's Metal toolchain, which is not installed
  on this machine: `xcrun metal --version` prints
  `error: cannot execute tool 'metal' due to missing Metal Toolchain; use: xcodebuild -downloadComponent MetalToolchain`.
  The same missing toolchain is why upstream's own `build-m1 / angle` CI job fails today (minecraft-linux/mcpelauncher-client
  PR 158 description, read 2026-12-17).
- A Vulkan-backend ANGLE for ES 3.1 from source: the same, with `angle_enable_vulkan=true` and `angle_enable_metal=false`,
  plus MoltenVK (KhronosGroup release v1.4.1 binary or its own build). No public recipe exists; upstream ships the Edge
  binary instead.

## Launch

Moved to S-8 (docs/tasks/S-8-core-first-launch.md) on 2026-12-17: the game files come from bmac's own download
(T-023, game 1.21.72.01), not from the upstream launcher. S-8 adds the launch command, its log tail and the GL version
line to this ADR. The command template and the ANGLE set-up are in docs/upstream/core-build.md.

## Decision

Confirmed by Nasir on 2026-12-17: **bmac-core is based on upstream minecraft-linux/mcpelauncher-manifest `ng` at
`fb58aa2dbd966573844fc3fe53dadcddb6719009`**, with the bedrock-mc changes bmac needs carried as small patches of our own.
The fork is github.com/Riftal-Games/bmac-core (default branch `ng`, which contains `fb58aa2`), and `core.lock` pins it.

Why:

- Both build on this Mac with the same flags, the same Homebrew packages, no Qt, and within 6 s of each other. The
  build does not separate them.
- bedrock-mc is a superset of upstream in the submodules that matter (upstream pins are ancestors), but its top-level
  repo has its own history and lags upstream in `ext/curl.cmake`. Rebasing bmac-core on upstream means rebasing on one
  maintainer, not on a fork that itself has to merge upstream by hand (its AGENTS.md: sync automation removed).
- bedrock-mc's macOS story is "replace the client inside the installed upstream app". It adds no ANGLE, MoltenVK or
  packaging, which are the hard parts for bmac.
- Its extras that bmac wants are small and separable: `MCPELAUNCHER_ANGLE_DIR` (a few lines in `main.cpp`), the quit
  watchdog (sent upstream as mcpelauncher-client PR 150), the Darwin condvar fix (libc-shim PR 58), the HTTP timeouts.
  The agent socket is a rich control protocol; ADR-005 notes that such a channel bears on the arms-length reading, so
  bmac should not take it by default.

What would reopen it: S-8 shows that the game only starts with bedrock-mc's newer client or libc-shim commits, and
porting them is more than a handful of patches.

## Consequences

Easy:

- `scripts/fetch-core.sh` has the measured flags; they are the same for both bases.
- No Qt and no Homebrew packages beyond cmake, ninja and openssl@3.

Hard:

- **`scripts/fetch-core.sh` cannot clone the pinned fork yet.** The manifest's `.gitmodules` uses relative URLs
  (`../logger.git`, `../mcpelauncher-client.git`, 22 of 31 entries), which resolve against the fork's owner. Run on
  2026-12-17 with `BMAC_CORE_CACHE` in a scratch folder, the submodule step asked for
  `https://github.com/Riftal-Games/properties-parser.git` and stopped:
  `Failed to clone 'android-support-headers' a second time, aborting`. Either bmac-core carries a first patch that makes
  those URLs absolute (`https://github.com/minecraft-linux/<name>.git`), or `fetch-core.sh` rewrites them after
  `git submodule init`. Both are outside S-1's scope; M1 task 1 has to pick one. Until then, docs/upstream/core-build.md
  ("Clone") gives the rewrite by hand, checked on a clone of the fork. The S-1 scratch builds cloned the upstream repo
  directly and were not affected.
- ANGLE is the critical path, not the core. For 1.21.x bmac needs the `metal-freeze` arm64 build; for 1.26.x a
  Vulkan-backend ANGLE plus MoltenVK. Upstream ships a binary for both; only the Metal one has a source recipe, and the
  Vulkan one is a Microsoft-signed Edge binary.
- For the S-8 launch, ANGLE (`libEGL.dylib`, `libGLESv2.dylib`, arm64 `metal-freeze` build) is copied from the installed
  upstream launcher app's `Contents/Frameworks/` into a scratch folder, outside both repos; Nasir allowed this on
  2026-12-17. Nothing is run from that app. Shipping bmac needs its own ANGLE source (M1).
- The client links Homebrew OpenSSL by absolute path and finds ANGLE through rpath or `DYLD_LIBRARY_PATH`. A
  distributable bmac-core needs bundled `libcrypto` (and `libssl` on upstream's curl), an `LC_RPATH`, and no
  `DYLD_*` reliance under the hardened runtime (ADR-005 C).
- `scripts/fetch-core.sh` builds with `ninja -C "$cache/build"`, the default `all` target, which S-1 did not measure:
  the measurement built only `mcpelauncher-client`, and `all` also builds the other targets and downloads
  `gamecontrollerdb.txt` from SDL_GameControllerDB `master`. M1 should either build `mcpelauncher-client` only or
  measure `all`.
- Every configure downloads unpinned archives without checksums (json, GLFW, curl, gamecontrollerdb). M1 should pin
  hashes or vendor them in bmac-core.

Open:

- The first terminal launch, its log and the GL version line (S-8).
- ES 3.1 on a 1.26.x build stays open. It needs a 1.26.x game folder, an `mvk-angle` folder (Vulkan-backend ANGLE plus
  MoltenVK 1.4.x and its ICD JSON) next to the client as `../Frameworks/mvk-angle/`, and a log showing `OpenGL ES 3.1`.
  The only known evidence so far is a closed, unmerged PR description (mcpelauncher-client PR 158:
  `ANGLE (Apple, Vulkan 1.1.334 (Apple M1 Max), MoltenVK-0.2.2209)`, OpenGL ES 3.1, game 1.26.60.4).
- Whether bmac may redistribute the Edge-derived `mvk-angle` binaries (ADR-005).
