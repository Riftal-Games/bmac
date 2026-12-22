# Third-party licenses in a shipped bmac

Not legal advice. Research for ADR-005, done 2026-12-17 (spike S-5). Every row names where its license was read.

Scope: what a signed `bmac.app` (M6) would bundle, plus what it would fetch or start at run time. The game
itself (APK, `.so`, assets) is never bundled (Hard rule 1); it is listed at the end for the terms that apply to it.

ADR-001 (engine base, ANGLE and MoltenVK sources) and ADR-003 (sign-in components) are not merged yet. This file
uses the upstream defaults below; ADR-005 Consequences lists what to re-check once they land.

## Sources and pins

| Key | Repo | Commit | Notes |
|---|---|---|---|
| U | github.com/minecraft-linux/mcpelauncher-manifest | `fb58aa2dbd966573844fc3fe53dadcddb6719009` | Default branch on 2026-12-17. Submodule SHAs below are the ones this commit pins |
| B | github.com/bedrock-mc/mcpelauncher-manifest | `ecc69c3c88b93b09d20ec03082eb16a8e19a8c5a` | Branch `agent`. Same submodules as U except `mcpelauncher-client`, `game-window`, `libc-shim` (bedrock-mc forks) and newer `mcpelauncher-common`, `mcpelauncher-core`, `mcpelauncher-webview` pins |
| MB | github.com/minecraft-linux/macos-builder | `3b132e6594adf3d21a48a04cda6ab214830fd992` | How upstream assembles its macOS `.app` (`__main__.py`, `.github/workflows/main.yml`, `m1.yml`) |
| MSA | github.com/minecraft-linux/msa-manifest | `dc2c2d6edb72613239307760da084768dedf4908` | Xbox sign-in daemon and its UIs |
| UI | github.com/minecraft-linux/mcpelauncher-ui-manifest | `2e9fdafd374127385158d714e24f29da36cf276a` | Upstream Qt launcher UI, Google Play download. bmac replaces the UI; only the Google Play parts may matter (M3) |
| T | github.com/tauri-apps/tauri, tag `tauri-cli-v2.12.6` | `9319e539f34237035cb4693bed9246660bc0a926` | `@tauri-apps/cli` 2.12.6 is what `package.json` pins |

Method: for each submodule, `gh api repos/<owner>/<repo>/license?ref=<pinned sha>` (GitHub's license detection on
that commit). Where it found nothing, the root of that commit was listed and the sources grepped for license headers.

Obligation shorthand:

- **notice**: ship the copyright line and license text with the app (for example an "Acknowledgements" file in `Contents/Resources`).
- **source offer**: GPL-3.0 section 6 (or LGPL / MPL equivalent): give recipients the Corresponding Source of the shipped binary,
  either alongside it or by a written offer / equivalent access "for as long as you distribute the object code"
  (gnu.org/licenses/gpl-faq.html#SourceAndBinaryOnDifferentSites, accessed 2026-12-17).
- **limits**: terms that restrict who may redistribute, or how.

## 1. Engine: bmac-core (GPL fork of mcpelauncher), started as a child process

Built from U or B with the client only (`BUILD_UI=OFF`, as in MB `m1.yml` and B `scripts/build-macos-client.sh`).
Only submodules the U `CMakeLists.txt` adds on macOS are listed (`eglut`, `linux-gamepad`, `mcpelauncher-linux-bin` are Linux-only).

### Where the engine's parts live since T-053

Recorded 2026-12-19. The tables below are the S-5 research against the upstream repositories and still describe
what each part's own files say. What changed is where bmac-core takes them from: every submodule is a
Riftal-Games repository (core-build.md, "Engine repositories").

| Group | Repositories | How they are held | Open note for ADR-005 |
|---|---|---|---|
| Licence file present | 20 standalone copies with full history, among them the linker, libjnivm, game-window, SDL and Dear ImGui | README names upstream and the licence its file states (MIT, Unlicense or Zlib) | None beyond the notices listed below |
| AOSP parts of the linker | android_core, android_bionic (standalone copies) | android_core: Apache-2.0 by `NOTICE` and `MODULE_LICENSE_APACHE2`. android_bionic: no licence file at the root | bionic states its licences per directory (`libc/NOTICE`, `libc/MODULE_LICENSE_BSD` and others); a shipped build needs the notices of the directories it compiles, not one file |
| No licence file | mcpelauncher-client, mcpelauncher-core, mcpelauncher-common, libc-shim, minecraft-imported-symbols, mcpelauncher-errorwindow, mcpelauncher-webview, android-support-headers, osx-elf-header | GitHub forks, not standalone copies, so that they stay inside what GitHub's terms allow; each README says upstream states no licence and claims none | ADR-005 question 4 is unchanged: there is still no grant in these repositories. bmac's own commits sit on the `bmac` branch of client, core and libc-shim |
| Prebuilt libraries | mcpelauncher-mac-bin (new repository, one commit, no upstream history) | The tree of upstream `24794e34` without `lib/native/*/libfmod.dylib` | The remaining `.so` files have no pinned source and upstream has no licence file; the table of files, hashes and stated origins is in core-build.md, "mcpelauncher-mac-bin" |
| Not taken | mcpelauncher-linux-bin | Submodule dropped | Its history holds FMOD binaries |

FMOD is no longer in anything bmac-core checks out: the client logs that the host library is missing and uses
the game's own Android FMOD. Whether to ship FMOD at all stays ADR-005 question 5. 1.26.71.1 loaded a
world that way (T-053). Sound itself was not checked.

| Part | License | Source (repo @ pinned commit) | Obligation |
|---|---|---|---|
| mcpelauncher-manifest (top level, build glue) | GPL-3.0 | U `LICENSE`; B `LICENSE` (identical header) | notice; source offer for the whole bmac-core binary |
| mcpelauncher-client | **No license file, no headers** | minecraft-linux/mcpelauncher-client @ `78904982`; bedrock-mc/mcpelauncher-client @ `7834737b` (root: `.clang-format .github CMakeLists.txt CPackSettings.cmake src`) | Treated as GPL-3.0 through the manifest, but no grant in the repo itself. See ADR-005 question 4. The bedrock-mc release notes say "GPL-3.0" (B `scripts/README-release.md`) |
| mcpelauncher-core | **No license file, no headers** | minecraft-linux/mcpelauncher-core @ `8ada1e6c` (U), `d8062599` (B) | as client |
| mcpelauncher-common | **No license file, no headers** | minecraft-linux/mcpelauncher-common @ `d25a7e9e` (U), `c5c88d91` (B) | as client |
| libc-shim | **No license file**; some files carry Apache-2.0 (AOSP) and BSD (UC Regents) headers | minecraft-linux/libc-shim @ `ff730325` (U); bedrock-mc/libc-shim @ `f7e7de47` (B) | as client, plus notice for the AOSP/BSD files |
| minecraft-imported-symbols | No license file, no headers | minecraft-linux/minecraft-imported-symbols @ `05e670dd` | as client |
| osx-elf-header (`elf.h`) | LGPL-2.1-or-later (GNU C Library header) | minecraft-linux/osx-elf-header @ `c08b775e`, `include/elf.h` lines 1-16 | notice; header-only use |
| android-support-headers | Apache-2.0 (AOSP and Khronos headers) | minecraft-linux/android-support-headers @ `6c4fe11f` (no LICENSE file; 13 files carry the Apache-2.0 header) | notice |
| mcpelauncher-linker | MIT | minecraft-linux/mcpelauncher-linker @ `1ac3ea6c` `LICENSE` | notice |
| linker submodule `bionic` | BSD-2-Clause (AOSP); `libc/MODULE_LICENSE_BSD` and `libc/NOTICE` | minecraft-linux/android_bionic @ `081b55b1` | notice |
| linker submodule `core` | Apache-2.0 (AOSP); `MODULE_LICENSE_APACHE2`, `NOTICE` | minecraft-linux/android_core @ `0235714f` | notice |
| libjnivm | MIT | ChristopherHX/libjnivm @ `f24b98c1` | notice |
| game-window | MIT | minecraft-linux/game-window @ `d073c2aa` (U); bedrock-mc/game-window @ `5e46f245` (B) | notice |
| GLFW (window system on macOS: `game-window/BuildSettings.cmake` sets `GLFW` for `APPLE`) | Zlib | minecraft-linux/glfw archive `446707b4` (U `ext/glfw.cmake`); repo license Zlib | notice (Zlib asks for it in source, not binaries; keep it anyway) |
| SDL3 (audio; `USE_SDL3_AUDIO` ON by default) | Zlib | libsdl-org/SDL @ `483e79bf` `LICENSE.txt` | as GLFW |
| Dear ImGui (overlay, `USE_IMGUI` ON) | MIT | ocornut/imgui @ `a0bfbe4d` `LICENSE.txt` | notice |
| logger, base64, file-util, properties-parser, arg-parser | Unlicense | minecraft-linux/* @ `6cd91de7`, `683817e8`, `47193f42`, `5210d2e1`, `ba9f5e2e` | none |
| simple-ipc, daemon-utils, msa-daemon-client | MIT | MCMrARM/simple-ipc @ `e71fdbdb`; minecraft-linux/daemon-utils @ `5b1f1bba`; minecraft-linux/msa-daemon-client @ `ceb38575` | notice |
| epoll-shim, file-picker, cll-telemetry, mcpelauncher-apkinfo, axml-parser | MIT | minecraft-linux/epoll-shim @ `88650b21`, file-picker @ `32da109b`, cll-telemetry @ `3f991cb3`, mcpelauncher-apkinfo @ `b2f37605`; MCMrARM/axml-parser @ `e5d26109` | notice |
| mcpelauncher-errorwindow | No license file; Qt/QML UI | minecraft-linux/mcpelauncher-errorwindow @ `ee3a95d1` | Not needed: B builds with `-DENABLE_QT_ERROR_UI=OFF` (`scripts/build-macos-client.sh`). If enabled, Qt (LGPL-3.0) comes with it |
| curl (static, `USE_OWN_CURL` ON) | curl license (MIT-style) | curl.se tarball 8.21.0 or 8.0.1 (U `ext/curl.cmake` line 28-30); github.com/curl/curl `COPYING` | notice |
| nlohmann/json 3.7.3 (header-only) | MIT | U `ext/json.cmake`; github.com/nlohmann/json | notice |
| OpenSSL 3.x `libcrypto` (dylib; MB `m1.yml` builds 3.2 and installs it in `Contents/Frameworks`) | Apache-2.0 | github.com/openssl/openssl (repo license Apache-2.0 for 3.x) | notice; Apache-2.0 also needs NOTICE-file text carried if present |
| libpng (linked by mcpelauncher-core: `find_package(PNG)`) | PNG Reference Library License v2 | github.com/pnggroup/libpng `LICENSE.md` | notice. Homebrew dylib today: must be bundled or linked statically (ADR-001) |
| libzip | BSD-3-Clause | B `scripts/build-macos-client.sh` lists it as a build dep; github.com/nih-at/libzip `LICENSE` | notice, if it ends up linked |
| SDL_GameControllerDB `gamecontrollerdb.txt` (downloaded at build, `USE_GAMECONTROLLERDB` ON) | Zlib | U `ext/gamepad_mappings_download.cmake` (fetches `LICENSE` beside it); gabomdq/SDL_GameControllerDB | notice; data file |
| snmalloc | MIT | U `ext/snmalloc.cmake`; `USE_SNMALLOC` is OFF by default | none unless enabled |

### mcpelauncher-mac-bin: prebuilt libraries the core installs to `share/mcpelauncher/lib`

U `CMakeLists.txt` line 162 installs the whole `mcpelauncher-mac-bin/lib` directory. Repo: minecraft-linux/mcpelauncher-mac-bin @ `24794e34`.
Since T-053 bmac-core takes Riftal-Games/mcpelauncher-mac-bin instead, which leaves out the `libfmod.dylib` row below; the other rows are the same files.
**The repo has no LICENSE file at all**; root holds only `README.md` and `lib/`.

| File | License | Source | Obligation |
|---|---|---|---|
| `lib/native/arm64-v8a/libfmod.dylib` (FMOD Engine, universal x86_64+arm64) | **Proprietary: FMOD EULA (Firelight Technologies)** | No license text in mac-bin. The EULA text upstream ships is `FMod License.txt` in minecraft-linux/mcpelauncher-linux-bin @ `4eddeb01`. Current EULA: fmod.com/legal (JS-rendered; read through a search-engine summary on 2026-12-17, not verbatim) | **limits**: free grant is for personal, educational or non-commercial use only; FMOD must be "distributed as integrated into a Product only" and "not distributed as part of a game engine or tool set"; the current EULA also asks for the project to be registered on fmod.com. Credit line with "FMOD" and "Firelight Technologies Pty Ltd" required (clause 3 of the linux-bin copy). Includes Ogg Vorbis (BSD-3) and Google VR (Apache-2.0) notices. See ADR-005 question 5 |
| `lib/arm64-v8a/libc.so` (Android-ABI libc for the game) | Apache-2.0 WITH LLVM-exception | Built from minecraft-linux/llvm-project, per `lib/arm64-v8a/README.md`; that fork's `LICENSE.TXT` | notice; no source pinned for the binary (README names a repo, not a commit) |
| `lib/arm64-v8a/liblog.so`, `libjnivmsupport.so` | MIT | ChristopherHX/mcpelauncher-updates branches `m1-support-liblog` @ `213de6a4`, `m1-support-libjnivm` @ `73f800e2` (per the same README) | notice |
| `lib/arm64-v8a/libsqliteX.so` (and x86, x86_64) | SQLite core: public domain. JNI wrapper: SQLite Android Bindings (`org/sqlite/database/...` symbols in the binary) | `README.md`: "sqlite Version 3.50.4 ... from https://sqlite.org"; sqlite.org/android (accessed 2026-12-17) | none for SQLite; wrapper license not stated in mac-bin, check before shipping |

The core prefers this host `libfmod.dylib`, but `--disable-fmod` exists and the fallback is the game's own Android FMOD
through SDL3 audio (mcpelauncher-client @ `78904982`, `src/main.cpp` lines 161 and 447-453;
mcpelauncher-core @ `8ada1e6c`, `src/minecraft_utils.cpp` lines 66-75). So shipping `libfmod.dylib` is optional.

### Graphics: ANGLE and MoltenVK

For game 1.26.10+ the client looks for `<app>/Contents/Frameworks/mvk-angle/libEGL.dylib` and
`.../mvk-angle/MoltenVK_icd.json`, then sets `ANGLE_DEFAULT_PLATFORM=vulkan` and `VK_ICD_FILENAMES`
(mcpelauncher-client @ `78904982`, `src/main.cpp` lines 249-273). For older games it uses ANGLE on Metal from
`Contents/Frameworks/libEGL.dylib`, `libGLESv2.dylib` (MB `.github/workflows/main.yml` lines 692-703).
A public build recipe for the `mvk-angle` folder was not found (GitHub code search for `mvk-angle` and `MoltenVK` in
the minecraft-linux and bedrock-mc orgs, 2026-12-17, only hits the client source). ADR-001 must name it.

| Part | License | Source | Obligation |
|---|---|---|---|
| ANGLE `libEGL.dylib`, `libGLESv2.dylib` | BSD-3-Clause | google/angle @ `d107019f` `LICENSE`; minecraft-linux/angle branch `metal-freeze` @ `c7068f79` `LICENSE` (same text). MB `m1.yml` builds the `metal-freeze` branch with `angle_enable_vulkan=false` | notice, plus the notices of every `third_party/` component compiled in |
| ANGLE third-party code in a Vulkan-backend build | Various: abseil-cpp, glslang, SPIRV-Tools, SPIRV-Headers, Vulkan-Headers, vulkan-loader, vulkan_memory_allocator, zlib, astc-encoder, jsoncpp, rapidjson, among others | google/angle @ `d107019f` `third_party/` listing and `DEPS` lines 694-1420 | notice for each one actually linked; generate the list from the GN build, not by hand |
| MoltenVK (`libMoltenVK.dylib` + `MoltenVK_icd.json`) | Apache-2.0 | KhronosGroup/MoltenVK v1.4.2 @ `db660224` `LICENSE`; its `ExternalRevisions/` pins SPIRV-Cross, SPIRV-Headers, SPIRV-Tools, Volk, Vulkan-Headers, Vulkan-Tools, cereal | notice for MoltenVK and each bundled dependency |
| Vulkan loader, if ANGLE does not link it in | Apache-2.0 (with "more permissive" exceptions) | KhronosGroup/Vulkan-Loader `LICENSE.txt` | notice |

### Not bundled by bmac, but in upstream's `.app`

MB `__main__.py` puts these in its `.app` as well. bmac should ship none of them.

| Part | License | Source | Obligation |
|---|---|---|---|
| mcpelauncher-proprietary (icons only: `minecraft.icns`, `minecraft.svg`, `mcpelauncher-icon.png`, `mcpelauncher-icon-512.png`, `mcpelauncher-icon.svg`) | **None**; Minecraft-branded art | minecraft-linux/mcpelauncher-proprietary @ `f532839395ee2935f635ea9d356439bcf3b3ab2f` (root listing) | **limits**: no grant at all, and the Minecraft Usage Guidelines forbid Minecraft logos in third-party branding (see section 5 below). Do not bundle |
| Launcher icon `mcpelauncher-icon.icns` | Not stated | MB `__main__.py` downloads it from minecraft-linux/mcpelauncher-ui-qt @ `0b956a0f` | Do not bundle; bmac has its own icons |
| mcpelauncher-ui-qt | GPL-3.0 | minecraft-linux/mcpelauncher-ui-qt @ `62fba0d7` (pinned by UI) | Replaced by bmac's own UI |
| Qt frameworks (`macdeployqt`) | Qt WebEngine's Qt parts: LGPL-3.0, GPL-3.0, GPL-2.0 or commercial; Chromium parts up to LGPL-2.1. Other Qt modules not checked | MB `__main__.py` final step; doc.qt.io/qt-6/qtwebengine-licensing.html (accessed 2026-12-17) | Only if a Qt sign-in UI or webview is kept (ADR-003) |

## 2. Sign-in components

ADR-003 decides which of these bmac uses. Upstream defaults:

| Part | License | Source | Obligation |
|---|---|---|---|
| msa-daemon (Xbox/MSA token daemon, separate process) | MIT | minecraft-linux/msa-daemon @ `d5922bad` (pinned by MSA) | notice |
| msa (library) | MIT | minecraft-linux/msa @ `fb69b65c` | notice |
| rapidxml (used by msa) | BSL-1.0 or MIT, user's choice | minecraft-linux/rapidxml @ `8a5078a9` `license.txt` | notice |
| msa-ui-qt | GPL-3.0 | minecraft-linux/msa-ui-qt @ `1193b63a` | notice + source offer; pulls in Qt (LGPL-3.0). bmac aims to replace it |
| msa-ui-gtk | GPL-3.0 | minecraft-linux/msa-ui-gtk @ `65e4761a` | Linux UI; not for macOS |
| x-signin-ui-qt | GPL-3.0 | minecraft-linux/x-signin-ui-qt @ `ad657f48` (`main`, 2026-12-17) | notice + source offer, if used |
| mcpelauncher-webview (XAL sign-in webview) | **No license file** | freundTech/mcpelauncher-webview @ `cbd635c1` (U), `22413252` (B); links Qt5 WebEngineWidgets (`CMakeLists.txt`) | Unclear grant; plus Qt WebEngine terms: Qt parts LGPL-3.0/GPL, Chromium parts "most restrictive ... LGPL 2.1" (doc.qt.io/qt-6/qtwebengine-licensing.html, accessed 2026-12-17). A bmac-owned webview avoids both |
| simple-ipc, daemon-utils (MSA pins) | MIT | MCMrARM/simple-ipc @ `fb5734e2`; minecraft-linux/daemon-utils @ `f380f5b1` | notice |

Google Play download (only if M3 adopts it; ADR-002):

| Part | License | Source | Obligation |
|---|---|---|---|
| google-play-api | Apache-2.0 | minecraft-linux/Google-Play-API @ `873b9574` (pinned by UI) | notice |
| playdl-signin-ui-qt | MIT | minecraft-linux/playdl-signin-ui-qt @ `e51b73fa` | notice; Qt UI, bmac would replace it |
| mcpelauncher-extract | MIT | minecraft-linux/mcpelauncher-extract @ `365c00ff` | notice |

## 3. The launcher itself: Rust crates

Command: `cargo metadata --format-version 1 --filter-platform aarch64-apple-darwin --locked` in this repo
(Cargo.lock as of this branch, cargo 1.100.1). The graph has 250 non-workspace packages. Walking only normal
dependencies from the three workspace members, and not into proc-macro crates (which run at build time and are not in
the binary), leaves **198 crates that end up in `bmac` or `launcher-cli`**. The `e2e` feature is off in this resolve.

| License expression (as declared in each crate's Cargo.toml) | Crates |
|---|---|
| `MIT OR Apache-2.0` (incl. `Apache-2.0 OR MIT`, `MIT/Apache-2.0`, `Apache-2.0 / MIT`) | 122 |
| `MIT` | 26 |
| `Unicode-3.0` (ICU4X: icu_*, zerovec, yoke, tinystr, litemap, writeable, zerofrom, zerotrie, potential_utf) | 15 |
| `Zlib OR Apache-2.0 OR MIT` and permutations (objc2-*, tinyvec, raw-window-handle, miniz_oxide, dispatch2) | 12 |
| `Unlicense OR MIT` / `Unlicense/MIT` (memchr, aho-corasick, jiff, byteorder, walkdir, same-file) | 8 |
| `MPL-2.0` (cssparser, selectors, dtoa-short, option-ext) | 4 |
| `BSD-3-Clause` (alloc-no-stdlib, alloc-stdlib) | 2 |
| `Zlib` (foldhash, zlib-rs) | 2 |
| `Apache-2.0` | 1 |
| `Apache-2.0 AND MIT` (dpi) | 1 |
| `BSD-3-Clause AND MIT` (brotli) | 1 |
| `BSD-3-Clause/MIT` (brotli-decompressor) | 1 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` (unicode-ident) | 1 |
| `0BSD OR MIT OR Apache-2.0` (adler2) | 1 |
| `CC0-1.0 OR MIT-0 OR Apache-2.0` (dunce) | 1 |

Not in the counts above: `rfd` 0.17.2 (`MIT`), the macOS file panel, a direct dependency of bmac-app since T-114. It
brings no other new crate.

Obligations: notice for every crate (all MIT, BSD, Apache and Unicode licenses ask for the text in binary
distributions; Zlib asks only that its notice stay in source distributions, clause 3). The four MPL-2.0 crates are file-level copyleft: MPL-2.0 section 3.2(a) says "You must inform recipients of
the Executable Form how they can obtain a copy of such Source Code Form" (mozilla.org/MPL/2.0, accessed 2026-12-17); they are unmodified crates.io
releases, so a link to them meets that. No crate is GPL, LGPL or unlicensed (zero crates with an empty `license` field).
Tauri on macOS uses the system WKWebView, so no browser engine is bundled (tauri-docs @ `330a2926`,
`src/content/docs/reference/webview-versions.md` line 24).

## 4. The launcher itself: npm packages (bundled into the UI)

Command: `pnpm -r licenses list --prod --json` (pnpm 10.17.1). Production dependencies only; dev tools
(Vite, ESLint, TypeScript, Vitest, WebdriverIO) do not ship.

| License | Packages | Notes |
|---|---|---|
| MIT | 80 | react, react-dom, scheduler, radix-ui and 57 `@radix-ui/*`, `@floating-ui/*`, motion, framer-motion, motion-dom, motion-utils, zustand, react-remove-scroll and helpers, `@types/react`, `@types/react-dom`, csstype |
| Apache-2.0 OR MIT | 1 | `@tauri-apps/api` |
| 0BSD | 1 | tslib (no notice required) |

Obligation: notice for the MIT and Apache/MIT packages. Vite's minified bundle drops license comments unless told to keep them, so the notices must be generated into a file.

## 5. The game (never bundled, never fetched by bmac from anywhere but the user's own source)

| Part | Terms | Source | What it means for bmac |
|---|---|---|---|
| Minecraft: Bedrock Edition (Android build) | Minecraft EULA | minecraft.net/en-us/eula (accessed 2026-12-17) | "You may develop tools, plug-ins and services as long as they do not seem official or approved by us"; "Do not distribute or make commercial use of anything we've made without our permission"; "we need all game downloads and updates to come from a source that we authorize" |
| Minecraft name, brand, assets | Minecraft Usage Guidelines | minecraft.net/en-us/usage-guidelines (accessed 2026-12-17) | Do not redistribute the game or game files; do not look official; the Minecraft name only as a secondary, non-dominant element; no Minecraft logos; prominent disclaimer like "NOT AN OFFICIAL MINECRAFT [PRODUCT]. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT" |
| Upstream policy on APK import | Project rule, not a license | MB `README.md`: no playing from an APK without a valid Google Play licence; trial and Education excepted | Relevant to M3's "import a file the user already has" |
