# The compatibility mod's source: Riftal-Games/mcpelauncher-updates

Where bmac's build of `libmcpelauncher-updates.so` comes from (ADR-015 decision 2, T-077). What the mod does is in
latest-release.md, "What the public source does". The reproducible build and the release are T-078; nothing is
released from the repository yet, and no built file is in it.

Checked 2026-12-19 against both repositories with `git ls-remote`.

## Repository

| | |
|---|---|
| Repository | github.com/Riftal-Games/mcpelauncher-updates, public |
| Upstream | github.com/minecraft-linux/mcpelauncher-updates |
| Kind | copy (core-build.md, "Engine repositories"): standalone, not a GitHub fork, with upstream's `refs/heads/*`, `refs/tags/*` and history |
| Default branch | `bmac` |
| GitHub Actions | off, so upstream's `.github/workflows/cmake.yml` does not run |
| Releases | none (T-078) |

bmac maintains the copy on its own and sends nothing back upstream.

## Branches and tags

| Ref | Commit | What it is |
|---|---|---|
| `main` | `72ea6fd62808c0fcf73655b2c457a8628a30f7bf` | Upstream's `main`, unchanged |
| `enable-file-picking` | `d4d59cd8c0fa5a313d5be636826387bb6debb7f0` | Upstream's other branch, unchanged (2021, not used by bmac) |
| `pr-4` | `145560d04678cbc9dc7e9ee21476f3be2bc8d501` | The head of upstream's open pull request 4 (`refs/pull/4/head`), five commits on `main`. Upstream has no branch for it; a copy of branches and tags does not bring it, so it was fetched by its ref and pushed as a branch |
| `bmac` | `8d53e9c5a1baa2a19763f953248968fb25cdf87d` | `pr-4` plus the four commits below |
| tags `v0.0.2`, `v26.0.2`, `v26.10.4`, `v26.10.4.2` | `e85c26a` | Upstream's, unchanged |
| tags `v26.30.0`, `v26.30.1`, `v26.40.0`, `v26.40.1`, `v27.0.22` | `72ea6fd` | Upstream's, unchanged |

The pushing machine's pre-push hook refused nothing here (core-build.md, "What the copies leave out").

## bmac's commits

On `bmac`, oldest first, one concern each. All four are signed and carry a GitHub noreply address.

| Commit | Files | What it changes and why |
|---|---|---|
| `669650d` | `src/main.cpp` | The upper bound of the outer `androidAndChromeOSIntelArm64` check goes from `2604999` to `2607102`. That check preloads `patches/libPlayFabMultiplayer.so`. 1.26.71.1 is version code 972607101, offset 2607101, and the bound is exclusive, so the preload covers releases up to 1.26.71.1 and nothing later (Nasir, T-077 log). The inner check that copies `patches/v1.26.0.2/` keeps `2604999`, so that copy never runs for 1.26.71.1 |
| `1fc6c17` | `src/validation.hpp` (removed), `src/main.cpp`, `CMakeLists.txt` | Removes the Google Play validation code: the header, the `MCPELAUNCHER_UPDATES_VALIDATE` option and the `ENABLE_VALIDATION` branches. That code asks the launcher for the player's Google credentials, checks a device in, uploads a device configuration, accepts Google Play's terms and downloads libraries of 1.26.0.2. bmac never built it; the commit takes it out of the branch instead of leaving it one CMake default away. `mod_init` and `mod_preinit` both call `add_symbols`, as they did with the option off |
| `6c26001` | `Google-Play-API/`, `protobuf/`, `include/` (removed), `CMakeLists.txt`, `Makefile`, `.gitignore` | Removes the vendored Google-Play-API and protobuf, which only the validation header used, with `include/google/protobuf/runtime_version.h`, their CMake settings and link line, and the Makefile's host `protoc` step. 2,291 files. The mod is built from `src/main.cpp` and `src/types.hpp` alone |
| `8d53e9c` | `README.md` | Adds "About this repository": credit to upstream, the MIT licence, and what the three branches are. Upstream's text above it is unchanged, including the "Untested" and anti-piracy lines |

Not on the branch: S-11's instrumentation (the `S-11 preload` lines and the `patches/libmaesdk.so` preload) and its
`2799999` bound. `git grep -n "S-11"` prints nothing.

`git grep -n -i -E 'checkin|acceptTos|tos_token|google'` on `bmac` prints three README lines and nothing else:
upstream's sentence about `MCPELAUNCHER_UPDATES_VALIDATE=OFF` (line 13) and two lines of bmac's note saying the
option and the code are gone.

## What is still there

Facts for whoever reads the copy, none of them decided here:

- **`main`, `pr-4` and the tags still hold the validation code and both vendored libraries.** They are upstream's
  commits, kept as they are. Only `bmac` is without them.
- **The PairIP bridge is still in `src/main.cpp`.** `JNI_OnLoad` registers `com/pairip/VMRunner.invoke` and loads
  `libpairipcore.so` unless the mod is built with `MCPELAUNCHER_UPDATES_STANDALONE=ON`, which bmac always passes
  (ADR-015 section 2). T-077 removes the validation code only. The option is off by default, as upstream set it.
- **Upstream's README paragraph on `MCPELAUNCHER_UPDATES_VALIDATE`** describes `pr-4`. On `bmac` the option does not
  exist; bmac's note below it says so.
- **The `Makefile`** still has upstream's `playfab` target, which downloads PlayFab v1.9.0, too old for 1.26.71.1
  (ADR-011), and `release_zips`. bmac does not use the Makefile.
- **Old history holds four prebuilt Windows files.** `Webserver/deps/Windows/ARM/libcrypto-1_1.dll`,
  `libssl-1_1.dll`, `libcrypto.lib` and `libssl.lib` (OpenSSL 1.1 by their names) were added in `5b4a325`
  (2021-09-18) and removed in `87f3f42` (2026-04-04). They are in the tags at `e85c26a`, in `enable-file-picking`
  and in the history of `main`, not in any current tree of `main`, `pr-4` or `bmac`. No licence text sits beside
  them. A copy with upstream's history cannot leave them out. None is a game file.
- **A `.DS_Store`** is tracked at the root since upstream's `87f3f42`.

## Licences as stated

What each file says; this decides nothing (ADR-005).

| What | Where | As stated |
|---|---|---|
| The mod | `LICENSE` on `main`, `pr-4`, `bmac` | MIT, "Copyright (c) 2026 Christopher Homberger" |
| The mod at the 2021 tags | `LICENSE` at `e85c26a` | MIT, "Copyright (c) 2021 Christopher Homberger" |
| The mod before 2021-08-20 | `LICENSE.txt`, removed by `9a65f33` ("Remove GPL Code") | A 674-line `LICENSE.txt`, the length of the GPL-3.0 text, with submodules of the engine. Only in history |
| Google-Play-API | `Google-Play-API/LICENSE` on `main` and `pr-4` | Apache-2.0. Not on `bmac` |
| protobuf 3.21.x | `protobuf/LICENSE` on `main` and `pr-4` | BSD-3-Clause, "Copyright 2008 Google Inc." Not on `bmac` |
| `Webserver/`, `libjnivm/` | their `LICENSE` files at `e85c26a` and on `enable-file-picking` | MIT, ChristopherHX (2020 and 2019). Only in the 2021 history |
| The four OpenSSL files | `Webserver/deps/Windows/ARM/` in history | No licence file beside them |

A binary built from `bmac` has `src/main.cpp` and the NDK's static C++ runtime in it and nothing else: its dynamic
section needs only `libm.so`, `libdl.so` and `libc.so`. The Google-Play-API and protobuf notices that ADR-015's file
table lists for S-11's build do not apply to it. The NDK runtime's own notice is a point for T-078.

## Build

ADR-015 section 2 without the removed option and without the host `protoc`, since nothing uses protobuf. Android NDK
27.1.12297006, CMake and Ninja, from the checkout's root:

```sh
cmake -S . -B android-arm64 -G Ninja -DANDROID_PLATFORM=21 -DANDROID_ABI=arm64-v8a \
  -DCMAKE_TOOLCHAIN_FILE="$ANDROID_NDK_ROOT/build/cmake/android.toolchain.cmake" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DMCPELAUNCHER_UPDATES_STANDALONE=ON
cmake --build android-arm64 --parallel
```

Four build steps, a few seconds. The output is `android-arm64/libmcpelauncher-updates.so`, 1,850,312 bytes.

Checked on 2026-12-19 on a fresh clone of `bmac` at `8d53e9c`:

- The build succeeds. So does the build of `1fc6c17`, which still has the vendored libraries and needs ADR-015's
  `protoc` step.
- `llvm-nm -a -C` and `llvm-nm -D -C` on the output show no symbol matching
  `validat|playapi|protobuf|checkin|accept_?tos|tos_token|google|gplay|inflate|OnRequest` (8,007 symbols in all).
  The only strings matching `google` are the three compiler identification lines that name the NDK's toolchain URL.
- **The hash is not stable across checkouts.** Two builds of the same commit in two folders gave
  `7495e89d…` and `0738fab4…`: the library is not stripped and carries debug information with the build path. A
  hash to pin is T-078's job.
- Launch: with the build in `launch-files/mods/` in place of S-11's, `scripts/smoke-launch.sh` passed for a
  1.26.71.1 profile. The client's log shows the mod loaded and, right after it,
  `launch-files/mods/patches/libPlayFabMultiplayer.so` mapped by the linker, which is the preload at the new bound.
  S-11's copy was put back afterwards (`a8dc3c48…`), so the local test files are as the manual page lists them.
  Not checked: a loaded world, sign-in, or any release other than 1.26.71.1.

## Per release

A new game release is outside the window until `669650d`'s bound moves. Before moving it, check the PlayFab export
set and the `libmaesdk.so` import set for that release (ADR-011, ADR-013, "What breaks per release").
