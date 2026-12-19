# ADR-015: How the files 1.26.71.1 needs beyond the engine reach a player's Mac

Flagged for Nasir. Not legal advice.

Status: accepted 2026-12-19 (Nasir; see Decision)
Date: 2026-12-19
Spike: S-15 (docs/tasks/S-15-launch-files-delivery.md)

Nothing was downloaded, copied or built for this spike. The files in `<data dir>/launch-files/` were only listed by
name and size. Hashes come from the earlier spikes' docs, or were computed from the scratch copies those spikes left
(said where). bmac's Application Support folder is `<data dir>`, the spikes' scratch area `<scratch>`.

## Context

With bmac-core at the `core.lock` pin, 1.26.71.1 loads a world (ADR-014, T-053), but only with seven files that are
neither engine nor game version. T-055 looks for them here:

```text
<data dir>/launch-files/
  mvk-angle/libEGL.dylib, libGLESv2.dylib, libMoltenVK.dylib, MoltenVK_icd.json
  mods/libmcpelauncher-updates.so
  mods/patches/libPlayFabMultiplayer.so
<data dir>/versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so   (a game version bmac downloads; stays there)
```

What each one is for:

- **The `mvk-angle` set** is the OpenGL ES 3.1 stack, ANGLE on Vulkan over MoltenVK. The client looks for it at
  `../Frameworks/mvk-angle` beside its own binary for every game from 1.26.10 on (client-cli.md). ADR-001, ADR-009, ADR-010.
- **The compatibility mod**, upstream's mcpelauncher-updates, preloads `patches/libPlayFabMultiplayer.so` before
  the game loads, so the game's PairIP-wrapped PlayFab is never used. For every version it also replaces one
  function of the compat libc (`__strlcpy_chk`) and wraps one in the game's `libc++_shared.so`
  (`__emutls_get_address`) (latest-release.md, "What the public source does"). ADR-010, ADR-011.
- **PlayFab 1.9.5** is Microsoft's public, unwrapped build, the one the mod preloads. 1.9.0 lacks ten `PFPubSub*`
  exports and crashes 1.26.71.1. ADR-011.
- **`libmaesdk.so` from 1.26.0.2.** 1.26.71.1's own copy leaves 188 imports for PairIP to fill, so it cannot load
  under the core, and 1.26.0.2's copy declares all of them. T-055's run folder links it in place of the game's copy.
  ADR-011, ADR-013 decision 1.

Rules from S-11 to S-14 hold for every option below. No prebuilt mod binary is ever run. The mod's Google Play part
(validation, which checks a device in, uploads a device configuration and accepts Google Play's terms) stays
compiled out. No protection result is faked.

On 2026-12-19 Nasir allowed the local test copies in `<data dir>/launch-files/`, and the main session put them
there. How the files reach other players is the question here. Neither bmac-core nor any Riftal-Games engine
repository holds them today (patches.md, `47d4314`). Since T-053 every engine submodule is a Riftal-Games
repository (core-build.md, "Engine repositories"), so a Riftal-Games repository is also a possible home for the
mod's source and for an ANGLE/MoltenVK build recipe. Licences permitting, that is an option, not a step taken.

## The files

Sizes are the listing of `<data dir>/launch-files/` and `<data dir>/versions/1.26.0.2/` on 2026-12-19. The local
copies were not hashed for this spike. The sha256 column is the copy the spikes used, and the manual page's check
compares the local copies with it.

| File | Source of the copy in use | Licence as stated | Size (bytes) | sha256 |
|---|---|---|---|---|
| `mvk-angle/libEGL.dylib` | Installed upstream launcher app (`CFBundleVersion` 0.2.565), `Contents/Frameworks/mvk-angle/`, copied in S-10. The app's files are taken from the `mvk-angle-exp1` release zip by macos-builder `27a68239` (ADR-001); not byte-compared with the zip | ANGLE is BSD-3-Clause as a project. This binary is Microsoft Edge's build, signed `Developer ID Application: Microsoft Corporation`, and its git hash `f32fc54c74d9` is not in google/angle. No redistribution terms found (ADR-001) | 239,664 | `790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e` |
| `mvk-angle/libGLESv2.dylib` | as above | as above. Reports `2.1.44625 git hash: f32fc54c74d9` | 15,264,800 | `0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92` |
| `mvk-angle/libMoltenVK.dylib` | as above. The release notes say it comes from KhronosGroup/MoltenVK v1.4.1 | Apache-2.0 (licenses.md, "Graphics") | 10,646,416 | `6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487` |
| `mvk-angle/MoltenVK_icd.json` | as above | Part of MoltenVK, Apache-2.0. A 179-byte JSON file: `library_path` `./libMoltenVK.dylib`, `api_version` 1.4.0, `is_portability_driver` true | 179 | `578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466` |
| `mods/libmcpelauncher-updates.so` | Built in S-11 from minecraft-linux/mcpelauncher-updates pull request 4 head `145560d`, with the version window widened (below). Validation off, PairIP bridge off. Used by S-11 run c4, S-13 and S-14 | MIT (`LICENSE`). Vendored and linked in: Google-Play-API (Apache-2.0, its own `LICENSE`), protobuf 3.21.x (BSD-3-Clause) | 1,867,272 | `a8dc3c489573ed2683d7ef1aa379249a26a926375cc8754d03c4306f6944858e` (computed for this ADR from S-11's build output in scratch; same size as the local copy) |
| `mods/patches/libPlayFabMultiplayer.so` | github.com/PlayFab/PlayFabMultiplayer release v1.9.5, asset `Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip`, entry `bin/arm64-v8a/libPlayFabMultiplayer.so`, downloaded in S-11 | MIT per the repository (latest-release-run.md, "Downloads"). The zip itself has no licence file (S-11's scratch copy, listed for this ADR) | 37,265,208 | `09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab` |
| `versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so` | Game version 1.26.0.2, downloaded in S-11 with `bmac versions download 1.26.0.2` and the owner's Google account | A game file: Minecraft EULA. No redistribution (licenses.md section 5, ADR-005 D, hard rule 1) | 6,621,376 | `2f0c734b3596758303b5bc884c02cc85b659ac97a173470b4add83a757291c87` |

Release archives with known hashes:

| Archive | Bytes | sha256 |
|---|---|---|
| minecraft-linux/angle release `mvk-angle-exp1`, `mvk-angle.zip` (the four `mvk-angle` files) | 9,464,213 | `0749de0e49e9322228e36bcf1b22109f9b18e4de45072929816c862a950a57e0` |
| PlayFab v1.9.5 Android release zip | 20,552,544 | `e70add39aac064af3f0d73844091d4ac60fea114256748ddd09e1e5ea0221541` |
| PlayFab v1.9.8 Android release zip (same 98 exports as 1.9.5) | 20,940,780 | `8e6c54964ff190ea6adf8c00113c7d8b64b911ac4d8c9c3c23d881ddb175b2a0` |

## Options, file by file

Four routes for each file:

- **Fetch**: bmac downloads it at setup or first launch from a fixed URL and refuses it unless the sha256 matches.
- **Build**: bmac builds it from source, either on the player's Mac or on bmac's side (CI or Nasir's Mac). A build
  on bmac's side reaches players as a Fetch of bmac's own artefact.
- **User supplies**: the player puts the file in place or points bmac at it.
- **Bundle (M6)**: it ships inside the signed `.app`.

The ADR-005 numbers below are its "Questions for Nasir". "ADR-011 terms" is ADR-011's mixing-versions question,
whether running the game with two of its libraries replaced by a tool is within the Minecraft EULA and Google Play's
terms for a user who owns the game. "ADR-010 terms" is the same question for routes B to D there, which replace or
satisfy the game's protected libraries. Substituting Microsoft's public PlayFab for the game's protected copy falls
under both, so the PlayFab rows cite both.

### 1. The `mvk-angle` set

None of the four files is a game file, and none of them bears on the ADR-011 terms question. They are only the
graphics stack.

| Route | What it means | Licence and terms facts | Open question |
|---|---|---|---|
| Fetch upstream's zip | Download `mvk-angle.zip` from minecraft-linux/angle `mvk-angle-exp1` by the hash above, then extract the four files | bmac would host nothing. But the two ANGLE files are Microsoft-signed Edge binaries with no source commit, and no terms for passing them on were found (ADR-001). The route also depends on upstream keeping a release titled experimental. Under a signed core with the hardened runtime, a dylib signed by another team fails library validation unless the core carries `disable-library-validation`. Re-signing a Microsoft binary instead is its own terms question (ADR-005 section C) | ADR-005 Q2 (what ships), Q9 (library validation); ADR-010 follow-up 6, which waits on ADR-005 for the Edge-derived ANGLE |
| Fetch MoltenVK from Khronos | Take `libMoltenVK.dylib` and its ICD file from KhronosGroup/MoltenVK's v1.4.1 release by hash. ANGLE still has to come from one of the other routes | Apache-2.0, notice with copies (licenses.md). The release asset's name, size and hash are not recorded yet | ADR-005 Q2 |
| Build | Build ANGLE with its Vulkan backend from google/angle and MoltenVK from source ("Rebuilding from source" below). On a player's Mac this needs depot_tools, a Chromium-sized checkout and Xcode, so in practice the build runs on bmac's side and players fetch the result | ANGLE is BSD-3-Clause and MoltenVK Apache-2.0. A shipped build needs the notices of every `third_party` component actually compiled in, taken from the GN build, not written by hand (licenses.md). bmac becomes the distributor of the binaries (ADR-005 B). Untested: no public recipe exists and none was tried (ADR-001, "Building ANGLE here") | ADR-005 Q2; whether a from-source ANGLE is worth doing now (question 3 below) |
| User supplies | The player copies the folder from the installed upstream launcher (what developers do; see the manual page) or from their own build, or picks a folder in bmac | Nothing passes through bmac. A signed core still needs `disable-library-validation` to load libraries signed by someone else | ADR-005 Q9 |
| Bundle (M6) | `Contents/Frameworks/mvk-angle/`, where the client already looks (ADR-010, "Easy") | With bmac's own build: BSD-3-Clause and Apache-2.0 notices from that build, every dylib re-signed with bmac's Team ID, and a JSON file inside a code folder, to test with `codesign --deep --strict` (ADR-005 section C). With the Edge build: bmac redistributes Microsoft-signed binaries under terms nobody has found | ADR-005 Q2; question 4 below |

`MoltenVK_icd.json` is 179 bytes of known content, so bmac could also write it itself next to whichever
`libMoltenVK.dylib` it gets. Nothing in its licence was found that rules this out.

#### Rebuilding the `mvk-angle` set from source

None of this was run. It is the starting point that ADR-001 recorded, plus MoltenVK's documented build:

- **ANGLE** (google/angle, BSD-3-Clause): depot_tools on `PATH`; in the checkout, `python3 scripts/bootstrap.py`
  and `gclient sync`; then `gn gen out/Release` with `target_cpu="arm64" is_debug=false angle_enable_vulkan=true
  angle_enable_metal=false angle_enable_swiftshader=false`; then `autoninja -C out/Release libEGL libGLESv2`.
  Open points: which google/angle commit to pin (Edge's `f32fc54c74d9` is not public); whether the build links the
  Vulkan loader in or needs a `libvulkan.dylib` beside it (upstream's folder has none); whether Xcode's Metal
  toolchain is needed with Metal off; and the build's size and time on this Mac.
- **MoltenVK** (KhronosGroup/MoltenVK, Apache-2.0), tag `v1.4.1` to match what runs today: `./fetchDependencies
  --macos`, then `make macos`, per its README. That gives `libMoltenVK.dylib` and `MoltenVK_icd.json`. MoltenVK pins
  its own dependencies in `ExternalRevisions/` (SPIRV-Cross, SPIRV-Headers, SPIRV-Tools, Volk, Vulkan-Headers,
  Vulkan-Tools, cereal), each with its own notice.
- Check the result the way S-11 did: `[GL] Version: OpenGL ES 3.1 (ANGLE ...)` in the client log and a loaded world.

### 2. The compatibility mod (`libmcpelauncher-updates.so`)

#### Exact source

- Repository: github.com/minecraft-linux/mcpelauncher-updates, MIT. Default branch `main` at `72ea6fd`
  (2026-04-04).
- What S-11 built: the head of open pull request 4, `145560d04678cbc9dc7e9ee21476f3be2bc8d501` (2026-09-06),
  five commits on top of `main` (`d01f567`, `2bdde1b`, `ffe5299`, `eb43242`, `145560d`). The pull request adds the
  two CMake options used below and widens `main`'s window from 1.26.02.x to 1.26.45.x. Its commits are reachable
  from `refs/pull/4/head`, not from a branch of the repository: `git fetch origin refs/pull/4/head` gets them.
- Vendored in the tree, not submodules: `Google-Play-API` (Apache-2.0) and protobuf 3.21.x (BSD-3-Clause). The
  CMake file links both into the mod whatever the options. Whether the linker drops their code when validation is
  off was not checked.

#### Build

Android NDK 27.1.12297006, CMake and Ninja. From the checkout's root: first a host `protoc` from the vendored
protobuf (15 s in S-10), then the mod for arm64 (17 s). The output is `android-arm64/libmcpelauncher-updates.so`.

```sh
cmake -S protobuf -B build-protoc -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -Dprotobuf_BUILD_TESTS=OFF -DCMAKE_POLICY_VERSION_MINIMUM=3.5
cmake --build build-protoc --parallel --target protoc
cmake -S . -B android-arm64 -G Ninja -DANDROID_PLATFORM=21 -DANDROID_ABI=arm64-v8a \
  -DCMAKE_TOOLCHAIN_FILE="$ANDROID_NDK_ROOT/build/cmake/android.toolchain.cmake" \
  -DProtobuf_PROTOC_EXECUTABLE="$PWD/build-protoc/protoc" -DProtobuf_INCLUDE_DIR="$PWD/protobuf/src" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DMCPELAUNCHER_UPDATES_VALIDATE=OFF -DMCPELAUNCHER_UPDATES_STANDALONE=ON
cmake --build android-arm64 --parallel
```

`MCPELAUNCHER_UPDATES_VALIDATE=OFF` leaves out `ENABLE_VALIDATION`, which is the Google Play check-in, device
upload, terms acceptance and the 1.26.0.2 `libmaesdk.so` download. `MCPELAUNCHER_UPDATES_STANDALONE=ON` makes
`JNI_OnLoad` return at once, so the PairIP bridge is skipped. The repository's own `Makefile` targets do the same
steps without these two options, and its `playfab` target downloads PlayFab v1.9.0, which is too old for 1.26.71.1.

#### The version window

The mod's `androidAndChromeOSIntelArm64(code, low, high)` in `src/main.cpp` is true when the game's version code
lies in `[prefix + low, prefix + high)` for any of the prefixes 970000000, 980000000, 1970000000 and 1980000000.
1.26.71.1 is version code 972607101, which is offset 2607101.

- At `145560d` the outer check, which does the PlayFab preload, is `(…, 2113000, 2604999)`, so 1.26.71.1 is
  outside it and the mod does only its libc patches.
- The change S-11 made is the upper bound of that outer check, from `2604999` to `2799999`. That one number is all
  a rebuild for 1.26.71.1 needs.
- The inner check, `(…, 2601000, 2604999)`, copies `patches/v1.26.0.2/` into the game folder. S-11 left it
  unchanged, so for 1.26.71.1 that copy never runs, which is what T-055 expects.
- The upper bound S-11 chose also turns the PlayFab preload on for every 1.26.7x to 1.27.x code, betas included.
  A bound just past 2607101 would keep it to the release that was checked. That is a choice for the task that
  builds the mod, not made here.
- The copy in use also carries two pieces of spike instrumentation in the same block: a line printed to stdout
  for each preload (`S-11 preload …`), and a preload of `patches/libmaesdk.so` when that file exists. T-055's
  layout has no such file, because `libmaesdk.so` goes in through the run folder. A rebuild for bmac would leave
  both out.

#### Options

Every route depends on the ADR-011 terms question, because the mod's job is to replace one of the game's
protected libraries.

| Route | What it means | Licence and terms facts | Open question |
|---|---|---|---|
| Fetch upstream's release | `mcpelauncher-updates-arm64-release.zip` (10,398,840 bytes, `v26.40.1`) | Ruled out by the S-11 rule: a prebuilt mod binary is never run. Its README also says the source "contains less code than the releases". It includes the Google Play part, and it stops at 1.26.40.30 (latest-release.md) | Listed for completeness only |
| Fetch bmac's own build | Build as above on bmac's side and publish the `.so` with its hash, for example as a release asset of a Riftal-Games repository. bmac fetches it by hash | MIT: the licence text travels with every copy. The Apache-2.0 and BSD-3-Clause notices of the vendored, linked libraries travel too. Publishing a binary is a public act, and bmac becomes its distributor (ADR-005 B) | ADR-011 terms; ADR-005 Q2; question 2 below (where the source lives) |
| Build on the player's Mac | bmac runs the build above locally | Needs the Android NDK, a multi-GB download from Google under the Android SDK licence terms, which its installer asks the user to accept (not re-read for this spike), plus CMake and Ninja. About 32 s of build once those are present | ADR-011 terms; whether bmac may ask players to install the NDK |
| User supplies | The player builds it and puts it in `launch-files/mods/` | The developer route (manual page). Not a realistic route for players | ADR-011 terms |
| Bundle (M6) | The `.so` inside the `.app` | MIT plus the vendored notices. It is an Android ELF, so codesign seals it as a resource, and how notarization treats ELF payloads is unchecked (ADR-005 section C, mac-bin row) | ADR-011 terms; ADR-005 Q2 |

#### A Riftal-Games repository for the mod's source

This is possible under the licence, and it is a public act, so it is Nasir's call (question 2). Nothing was created.

- Upstream has a MIT `LICENSE`, so a standalone copy with its history fits T-053's "copy" kind (core-build.md,
  "Engine repositories").
- T-053's copies take branches and tags, not pull-request refs. The five commits of pull request 4
  (`refs/pull/4/head`) would have to be pushed as a branch of their own. They were offered to a MIT-licensed
  repository, and ADR-005 cites GitHub's terms (D.6) for the rule that a contribution comes in under the repository's
  licence.
- bmac's changes would be commits on a `bmac` branch, one concern each, as for the engine: the window bound, and
  if wanted, removing the validation sources rather than only compiling them out. A public copy otherwise carries
  the code that checks a device in, uploads a device configuration and accepts Google Play's terms, plus the
  vendored Google-Play-API, even though bmac's build never compiles it.
- The upstream README says the mod is "Untested" and asks users not to use it for piracy. Those lines would be in
  the copy too.

### 3. PlayFab 1.9.5 (`mods/patches/libPlayFabMultiplayer.so`)

This is not a game file. Microsoft publishes it as a public release.

| Route | What it means | Licence and terms facts | Open question |
|---|---|---|---|
| Fetch | Download the v1.9.5 zip (20,552,544 bytes) from github.com/PlayFab/PlayFabMultiplayer, check the zip's hash, extract `bin/arm64-v8a/libPlayFabMultiplayer.so` and check its hash (both above) | MIT per the repository. The zip carries no licence text, so bmac would show the repository's. Each new game release needs an export-set check: the library must export what the game's own copy exports (98 symbols for 1.26.71.1). The wrong version crashes without a clear error (ADR-011 item 5) | ADR-011 terms; ADR-010 terms |
| Build | Not known to be possible. The spikes used release assets only, and whether the repository holds the library's source was not checked | n/a | ADR-011 terms; ADR-010 terms (if it proves possible) |
| User supplies | The player downloads the zip and places the library | Nothing passes through bmac | ADR-011 terms; ADR-010 terms |
| Bundle (M6) | 37 MB inside the `.app` (arm64 only) | MIT allows redistribution with the notice. The library carries its own copy of libHttpClient (ADR-014), and the notices of what is compiled into it were not checked. Same ELF-in-bundle point as the mod | ADR-011 terms; ADR-010 terms; ADR-005 Q2 |

### 4. `libmaesdk.so` from 1.26.0.2

This is a game file. Google Play, through the user's own account, is the only source, and it can never ship with
bmac (hard rule 1).

| Route | What it means | Licence and terms facts | Open question |
|---|---|---|---|
| Fetch the whole version | bmac downloads 1.26.0.2 as it downloads any version (5 files, 933.6 MB) and keeps it installed. T-055 links the library from there. This is what the local setup does today | The user's licensed download from an authorised source, so nothing is redistributed (ADR-011, "Terms"). The account risk is ADR-002's. Google Play's terms prompt, if it appears, is shown and never accepted silently (STATUS, M3a decisions) | ADR-011 terms; question 5 below (download, and whether without asking) |
| Fetch one split | Ask Google Play for 1.26.0.2's plan but download only `split_config.arm64_v8a.apk` (99.7 MB), extract the one library, check its hash | Same terms facts. bmac's download code would have to learn to fetch one split and to keep a library outside a version folder | ADR-011 terms; question 6 below |
| Fetch one entry | Ranged requests for just that entry inside the split, as upstream's mod does (latest-release.md, step 5) | Same terms facts. The transfer is about the entry's stored size: 6,621,376 bytes if stored uncompressed, not measured | ADR-011 terms; question 6 below |
| Build | Not possible from game sources. One untested lead: the library is Microsoft's 1DS telemetry SDK (`Microsoft::Applications::Events`, ADR-011), whose C++ SDK is published as microsoft/cpp_client_telemetry. Whether a build of it could export the 26 symbols 1.26.71.1 uses (ADR-013) and behave well enough was not examined, and its licence was not checked for this spike | n/a | ADR-011 terms; ADR-005 Q2 (if it proves possible) |
| User supplies | The player downloads 1.26.0.2 themselves from bmac's version list, an explicit step that settles "without asking", or points at a copy they own | The same download, chosen by the player | ADR-011 terms |
| Bundle (M6) | Never: it is a game file | Hard rule 1; ADR-005 D; licenses.md section 5 | none |

Whatever the route, the hash pins one build of 1.26.0.2. If Google Play ever serves a different build under that
version, bmac would refuse it rather than load an unknown library. ADR-013 decision 2 also describes choosing the
substitute release by a file check instead of a fixed version, which is untested beyond 1.26.0.2.

#### Cost of keeping all of 1.26.0.2

| | Transfer | On disk | Used |
|---|---|---|---|
| Whole version (today) | 933.6 MB: `base.apk` 22.8 MB, `split_install_pack.apk` 810.8 MB, `split_config.arm64_v8a.apk` 99.7 MB, two language and density splits of 0.1 MB each | 1.2 GB (`du`, 2026-12-19) | one 6.6 MB library, about 0.5% of the disk use |
| Native split only | 99.7 MB | 6.6 MB if only the library is kept | the same library |
| One entry by ranged reads | about 6.6 MB, not measured | 6.6 MB | the same library |

The whole-version route needs no new download code and also leaves a second, playable-looking version in the
player's list. ADR-010 keeps 1.26.x hidden by default, and whether 1.26.0.2 itself plays was not checked. The
smaller routes need download changes and keep a game file outside a version folder.

Whether bmac may start that download without asking is open. It is a second Google Play delivery the player did
not pick, made with their account, costing 933.6 MB, and it can raise the terms prompt. Without it, T-055 refuses
to start 1.26.71.1. That question is flagged for Nasir (question 5) and not answered here.

## What any route needs

- **Per-release checks.** Each new release can move the PlayFab export set, the `libmaesdk.so` import set and the
  mod's window (ADR-011, ADR-013, "What breaks per release"). A fetched or bundled file is right for one release
  only until those checks pass again.
- **Hash checks before launch.** T-059 reports whether a profile can start, and it would check these hashes.
- **No `mods/patches/v1.26.0.2/`.** T-055 refuses to start if it exists.
- **Signing at M6.** The three dylibs are loaded by dyld and fall under library validation. The two `.so` files and
  `libmaesdk.so` are loaded by the core's own linker, not by dyld.

## Scratch copies from S-10 to S-14

As of 2026-12-19 all of these are still in the agent's session scratch area, which a reboot or cleanup may clear.
The manual page points to them first and gives a fallback for each:

| Copy | Where | Fallback if cleared |
|---|---|---|
| `mvk-angle` set (S-10) | `<scratch>/S-10/up-fix/Frameworks/mvk-angle/` (also `pinned/`, `up/`, `bedrock/`) | The installed upstream launcher app's `Contents/Frameworks/mvk-angle/`, still installed. Otherwise `mvk-angle.zip`, which is a download and needs Nasir's go-ahead |
| Mod (S-11 build) | `<scratch>/S-11/mod/build-s11/`; copies in `<scratch>/S-11/mods-pf1.9.5/` and in the S-13 and S-14 runs' `data/mods/` | Rebuild as in section 2. The source clone is a fetch and the build is a build, so both need the go-ahead. A rebuild gives a different hash, to record then |
| PlayFab 1.9.5 (S-11) | `<scratch>/S-11/dl/playfab-1.9.5/bin/arm64-v8a/` and the zip beside it; copy in `<scratch>/S-11/mods-pf1.9.5/patches/` | Download the v1.9.5 zip again (go-ahead needed) |
| `libmaesdk.so` | `<data dir>/versions/1.26.0.2/`, not scratch | Download 1.26.0.2 again through bmac (question 5) |

## Decision

Nasir, 2026-12-19, answering the questions below (not legal advice):

1. **Terms (Q1):** accepted. bmac may run 1.26.71.1 for players who own it with Microsoft's public PlayFab 1.9.5 and
   1.26.0.2's `libmaesdk.so` in place of the game's protected copies, as with the Google Play download risk in
   ADR-002. Nothing is faked.
2. **The mod (Q2):** Riftal-Games keeps its own copy of mcpelauncher-updates: `main` plus `refs/pull/4/head` as a
   branch, and a `bmac` branch with the window bound and the Google Play validation sources removed (not only
   compiled out). Built `.so` files are published from it as release assets with their sha256.
3. **Graphics (Q3, Q4):** bmac fetches upstream's `mvk-angle.zip` (minecraft-linux/angle `mvk-angle-exp1`) by hash at
   setup, so bmac never hosts Microsoft's ANGLE. Before a signed app ships (M6), bmac builds its own ANGLE and
   MoltenVK; the recipe repository waits until then.
4. **`libmaesdk.so` (Q5, Q6):** fetched as part of the player's download of 1.26.71.1, with no extra prompt: only
   that library from 1.26.0.2, by ranged reads of its native split, checked by hash. No second version is installed.
5. **PlayFab and the mod (Q7):** fetched by hash at setup or first Play: PlayFab from Microsoft's GitHub release, the
   mod from the Riftal-Games release. Bundling is revisited at M6.
6. **Developer manual (Q8):** others may use `docs/manual/M1-launch-files.md`, but the graphics files come from
   upstream's zip by hash, not copied from an installed upstream launcher.

## Consequences

Easy:

- Every file has a known hash, and four of the seven have a public source with a stated licence: MoltenVK and its
  ICD file (Apache-2.0), the mod (MIT) and PlayFab (MIT).
- The mod rebuilds from public source with one number changed and two options, in about half a minute once the
  NDK is present.
- T-055 can be written against the layout now. Only where the files come from is open.

Hard:

- The two ANGLE dylibs have no public source and no known redistribution terms. Every route except a from-source
  ANGLE build leans on Microsoft's binary.
- `libmaesdk.so` can only come from Google Play through the player's account, so 1.26.71.1 costs a second game
  version download unless the download code learns to fetch less.
- Three of the files exist only because two protected libraries are replaced, so their routes all wait on the
  ADR-011 terms question.
- Every new game release re-opens the PlayFab version, the `libmaesdk.so` substitute and the mod's window.

Follow-up tasks, once Nasir answers: a launcher task per chosen route (fetch, build or prompt), a bmac-core or
Riftal-Games task if the mod's source moves there, a download change if 1.26.0.2 is to be fetched partially, and
M6 bundling for whatever he allows inside the `.app`.

## Questions for Nasir

1. **The ADR-011 terms question, with ADR-010's.** Is it acceptable, under the Minecraft EULA and Google Play's
   terms, for bmac to run 1.26.71.1 for a player who owns it with two of the game's libraries replaced by a tool:
   Microsoft's public PlayFab 1.9.5 in place of the protected one (ADR-010 terms as well), and 1.26.0.2's
   `libmaesdk.so` in place of 1.26.71.1's? The mod, PlayFab and `libmaesdk.so` routes all wait on this answer.
   Until then they stay local test copies.
2. **The mod's source in a public Riftal-Games repository.** Should Riftal-Games carry mcpelauncher-updates, as
   T-053 did for the engine: a standalone copy of `main` with `refs/pull/4/head` pushed as a branch, and bmac's
   window change on a `bmac` branch? If yes, should the validation sources be removed there, or only compiled out?
   And should built `.so` files be published from it?
3. **An ANGLE/MoltenVK build recipe in Riftal-Games.** Should Riftal-Games hold a recipe repository (pinned commits,
   GN arguments, a notices step, no copied source) so that bmac can produce its own `mvk-angle` set? Is a
   from-source ANGLE build worth the effort now, given that it has never been tried?
4. **The Microsoft-signed ANGLE.** May bmac fetch upstream's `mvk-angle.zip` onto players' Macs, or bundle its files
   at M6, given that the ANGLE dylibs are Microsoft-signed Edge builds with no source and no known terms? If they
   are used, or if players supply their own set, the signed core needs `disable-library-validation`, which is
   ADR-005 Q9. (ADR-010 follow-up 6.)
5. **Downloading 1.26.0.2 for `libmaesdk.so`.** May bmac download 1.26.0.2 with the player's account to get this one
   library? If so, may it start that download without asking, or only after an explicit step by the player?
6. **How much of 1.26.0.2 to keep.** Keep the whole version (933.6 MB transfer, 1.2 GB on disk, for a 6.6 MB
   library), or should the download learn to fetch only the arm64 split (99.7 MB) or one entry by ranged reads?
7. **Delivery per file.** For each of the `mvk-angle` set, the mod and PlayFab, which route: fetch by hash, build
   (for the mod: on bmac's side, so bmac publishes a binary, or on the player's Mac, so players install the Android
   NDK under Google's terms), user supplies, or bundle in the `.app` at M6 (ADR-005 Q2)? `libmaesdk.so` can never
   be bundled.
8. **The developer manual page.** May other developers and agents run `docs/manual/M1-launch-files.md` on their own
   Macs? Does copying the `mvk-angle` set from an installed upstream launcher stay allowed for that?
