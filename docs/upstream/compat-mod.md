# The compatibility mod's source: Riftal-Games/mcpelauncher-updates

Where bmac's build of `libmcpelauncher-updates.so` comes from (ADR-015 decision 2, T-077). What the mod does is in
latest-release.md, "What the public source does". The built library is a release asset of that repository (T-078,
"Release `bmac-1`" below); no built file is in its tree, and none is in bmac's.

Checked 2026-12-19 against both repositories with `git ls-remote`.

## Repository

| | |
|---|---|
| Repository | github.com/Riftal-Games/mcpelauncher-updates, public |
| Upstream | github.com/minecraft-linux/mcpelauncher-updates |
| Kind | copy (core-build.md, "Engine repositories"): standalone, not a GitHub fork, with upstream's `refs/heads/*`, `refs/tags/*` and history |
| Default branch | `bmac` |
| GitHub Actions | off, so upstream's `.github/workflows/cmake.yml` does not run |
| Releases | `bmac-1` (below) |

bmac maintains the copy on its own and sends nothing back upstream.

## Branches and tags

| Ref | Commit | What it is |
|---|---|---|
| `main` | `72ea6fd62808c0fcf73655b2c457a8628a30f7bf` | Upstream's `main`, unchanged |
| `enable-file-picking` | `d4d59cd8c0fa5a313d5be636826387bb6debb7f0` | Upstream's other branch, unchanged (2021, not used by bmac) |
| `pr-4` | `145560d04678cbc9dc7e9ee21476f3be2bc8d501` | The head of upstream's open pull request 4 (`refs/pull/4/head`), five commits on `main`. Upstream has no branch for it; a copy of branches and tags does not bring it, so it was fetched by its ref and pushed as a branch |
| `bmac` | `fb40a9993cb9de5d7ae5b427e1b71d6ba4fb7fdd` | `pr-4` plus the six commits below |
| tags `v0.0.2`, `v26.0.2`, `v26.10.4`, `v26.10.4.2` | `e85c26a` | Upstream's, unchanged |
| tags `v26.30.0`, `v26.30.1`, `v26.40.0`, `v26.40.1`, `v27.0.22` | `72ea6fd` | Upstream's, unchanged |
| tag `bmac-1` | `fb40a99` | bmac's, signed and annotated: the commit release `bmac-1` was built from |

The pushing machine's pre-push hook refused nothing here (core-build.md, "What the copies leave out").

## bmac's commits

On `bmac`, oldest first, one concern each. All six are signed and carry a GitHub noreply address.

| Commit | Files | What it changes and why |
|---|---|---|
| `669650d` | `src/main.cpp` | The upper bound of the outer `androidAndChromeOSIntelArm64` check goes from `2604999` to `2607102`. That check preloads `patches/libPlayFabMultiplayer.so`. 1.26.71.1 is version code 972607101, offset 2607101, and the bound is exclusive, so the preload covers releases up to 1.26.71.1 and nothing later (Nasir, T-077 log). The inner check that copies `patches/v1.26.0.2/` keeps `2604999`, so that copy never runs for 1.26.71.1 |
| `1fc6c17` | `src/validation.hpp` (removed), `src/main.cpp`, `CMakeLists.txt` | Removes the Google Play validation code: the header, the `MCPELAUNCHER_UPDATES_VALIDATE` option and the `ENABLE_VALIDATION` branches. That code asks the launcher for the player's Google credentials, checks a device in, uploads a device configuration, accepts Google Play's terms and downloads libraries of 1.26.0.2. bmac never built it; the commit takes it out of the branch instead of leaving it one CMake default away. `mod_init` and `mod_preinit` both call `add_symbols`, as they did with the option off |
| `6c26001` | `Google-Play-API/`, `protobuf/`, `include/` (removed), `CMakeLists.txt`, `Makefile`, `.gitignore` | Removes the vendored Google-Play-API and protobuf, which only the validation header used, with `include/google/protobuf/runtime_version.h`, their CMake settings and link line, and the Makefile's host `protoc` step. 2,291 files. The mod is built from `src/main.cpp` and `src/types.hpp` alone |
| `8d53e9c` | `README.md` | Adds "About this repository": credit to upstream, the MIT licence, and what the three branches are. Upstream's text above it is unchanged, including the "Untested" and anti-piracy lines |
| `18f2f62` | `scripts/build-bmac.sh`, `README.md` | Adds the build script for bmac's releases and a README section on rebuilding one. A plain CMake build was unstripped and carried the build path, so two checkouts of one commit gave two hashes. The script refuses any NDK other than 27.1.12297006, sets `MCPELAUNCHER_UPDATES_STANDALONE=ON`, builds without debug information, strips, and maps the checkout's and the NDK's paths to fixed names (T-078) |
| `fb40a99` | `scripts/build-bmac.sh` | The script stops when the checkout's or the NDK's path has a space in it. Both go to the compiler through `CMAKE_CXX_FLAGS`, which CMake splits at spaces, so such a path failed during configuration with an error that does not name the cause (T-078) |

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
  `libpairipcore.so` unless the mod is built with `MCPELAUNCHER_UPDATES_STANDALONE=ON`, which
  `scripts/build-bmac.sh` always passes (ADR-015 section 2). T-077 removes the validation code only. The option is
  off by default, as upstream set it, so a plain CMake build of `bmac` has the bridge in it.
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

A binary built from `bmac` has `src/main.cpp` and parts of the NDK in it and nothing else: the static C++ runtime
(libc++, libc++abi), the compiler's runtime and the C start-up objects. Its dynamic section needs only `libm.so`,
`libdl.so` and `libc.so`. The Google-Play-API and protobuf notices that ADR-015's file table lists for S-11's build
do not apply to it.

Release `bmac-1` carries the mod's `LICENSE` and, for the NDK parts, the NDK's own two notice files unchanged:
`NOTICE` (522,923 bytes, the notice file at the NDK's root) and `NOTICE.toolchain` (806,124 bytes; the toolchain's,
where libc++ and libc++abi state "dual licensed under both the University of Illinois" licence and MIT, and the
Apache-2.0 text with LLVM exceptions appears). They are the whole files, which cover far more than the linked
parts. Not worked out here (ADR-005): which notices a binary with these parts has to carry, and which entries of
`NOTICE` are the C start-up objects' (neither file names bionic).

## Build

`scripts/build-bmac.sh` on `bmac`, from any checkout whose path has no space in it. It needs the Android NDK
27.1.12297006, CMake and Ninja:

```sh
ANDROID_NDK_ROOT=/path/to/ndk/27.1.12297006 scripts/build-bmac.sh
```

It removes `android-arm64/` and `out/bmac/`, then runs ADR-015 section 2's arm64 step without the removed
validation option and without the host `protoc`, since nothing uses protobuf:

| Setting | Why |
|---|---|
| `Pkg.Revision` in the NDK's `source.properties` must be `27.1.12297006` | Another compiler or runtime gives other bytes. Any other version, or no NDK, exits 2 before anything is built |
| `-DANDROID_PLATFORM=21 -DANDROID_ABI=arm64-v8a -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5` | As ADR-015 section 2 |
| `-DMCPELAUNCHER_UPDATES_STANDALONE=ON` | Leaves the PairIP bridge out |
| `-g0` | The NDK's toolchain file always adds `-g`, and the linker's build id is computed over the debug information too |
| `-ffile-prefix-map` for the checkout (`mcpelauncher-updates`) and for the NDK (`ndk`) | A header that uses `__FILE__` would put either path in the library. The current build has no such string, so today this is a guard |
| `-Wl,--strip-all` | No symbol table beyond the dynamic one |

It copies the library, the repository's `LICENSE` and the NDK's `NOTICE` and `NOTICE.toolchain` (as `NDK-NOTICE`
and `NDK-NOTICE.toolchain`) to `out/bmac/`, writes `SHA256SUMS` there and prints the library's size and sha256.

Checked on 2026-12-19, macOS arm64, the NDK's macOS build (`darwin-x86_64` tools), CMake 4.3.1, Ninja 1.13.2:

- **Two fresh clones of `fb40a99` at two paths gave the same library**, byte for byte (`cmp`), and the same
  `SHA256SUMS`: 1,002,672 bytes, sha256 `e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b`,
  build id `db934abd39c8f36913ab83ef5be302231dd8e7fd`. So did a build of `18f2f62` with a copy of the NDK at
  another path. T-077's plain build was 1,850,312 bytes and differed between checkouts.
- `file`: ELF 64-bit LSB shared object, ARM aarch64, dynamically linked, stripped. `NEEDED` is `libm.so`,
  `libdl.so`, `libc.so`. The dynamic symbols still export `mod_preinit`, `mod_init` and `JNI_OnLoad`.
- `strings -a` finds no `S-11`, nothing matching
  `play\.google|android\.clients|googleapis|/fdfe|checkin|accounts\.google`, and no build path. The only strings
  with `google` are the two compiler identification lines that name the NDK toolchain's source URL.
- An NDK folder whose `source.properties` says 26.3.11579264 is refused, as is a checkout path with a space.

Not checked: the NDK's Linux build, or another CMake or Ninja version. The script prints the versions it ran with.
T-077's checks of its plain build (no validation symbols among 8,007, the build of `1fc6c17`) were not repeated.

## Release `bmac-1`

| | |
|---|---|
| Release | https://github.com/Riftal-Games/mcpelauncher-updates/releases/tag/bmac-1 |
| Tag | `bmac-1`, on `fb40a9993cb9de5d7ae5b427e1b71d6ba4fb7fdd` |
| Asset | https://github.com/Riftal-Games/mcpelauncher-updates/releases/download/bmac-1/libmcpelauncher-updates.so |
| Size | 1,002,672 bytes |
| sha256 | `e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b` |
| Other assets | `SHA256SUMS` (331 bytes), `LICENSE` (1,078), `NDK-NOTICE` (522,923), `NDK-NOTICE.toolchain` (806,124) |

The notes give the source commit, the NDK version, the command and the hash. Publishing it is ADR-015 decisions 2
and 5. PlayFab is not in the release; bmac fetches it from Microsoft's (T-080).

To check the release against the source: clone the repository, check out `bmac-1`, run the script as above and
compare its last line with the asset's hash.

```sh
curl -sL https://github.com/Riftal-Games/mcpelauncher-updates/releases/download/bmac-1/libmcpelauncher-updates.so \
  | shasum -a 256
```

Checked on 2026-12-19 after publishing:

- The command above prints `e86e24c3…3b3420b`, and `shasum -a 256 -c SHA256SUMS` passes for the five downloaded
  assets.
- Launch: with the downloaded asset in `launch-files/mods/` in place of S-11's, `scripts/smoke-launch.sh` passed
  for a 1.26.71.1 profile. The client's log has `[ModLoader] Loaded 1 mods` and, right after the mod,
  `launch-files/mods/patches/libPlayFabMultiplayer.so` mapped by the linker. S-11's copy was put back afterwards
  (`a8dc3c48…`), so the local test files are as the manual page lists them.
- Not checked here: a loaded world (`Player Spawned`), sign-in, or any release other than 1.26.71.1. The smoke
  launch stops the game once it has rendered. No screenshot: the shell has no Screen Recording permission.

A release is never rebuilt in place. A change to the source or the build is a new commit, tag and release
(`bmac-2`), and the hash bmac pins moves with it (T-082).

## Per release

A new game release is outside the window until `669650d`'s bound moves. Before moving it, check the PlayFab export
set and the `libmaesdk.so` import set for that release (ADR-011, ADR-013, "What breaks per release").
