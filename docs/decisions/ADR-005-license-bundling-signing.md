# ADR-005: Launcher license, bundling and signing options
Flagged for Nasir. Not legal advice.

Status: proposed
Date: 2026-12-17
Spike: S-5

## Context

Three decisions are open (docs/PLAN.md, "Decisions for Nasir"): the launcher's license, whether to ship signed
public builds or stay source-only, and an Apple Developer ID for M6. The repo is public and has no license, so all
rights are reserved today (README, "License"). M6 plans to bundle the core, ANGLE and MoltenVK inside the app, then
sign, notarize and ship a DMG.

How the pieces talk to each other, which matters for the license question:

- `bmac` (Tauri, this repo) starts `bmac-core` (the GPL-3.0 mcpelauncher fork) as a child process with command-line
  arguments and reads its log output (CLAUDE.md, PLAN "What we are building", M1 seed task 3). No core source is copied in (Hard rule 3).
- `bmac-core` loads the Android build of the game into its own process with a custom ELF linker, and loads ANGLE,
  MoltenVK and optionally FMOD as dylibs (docs/upstream/licenses.md, section 1).
- Xbox sign-in in upstream is a separate daemon process (`msa-daemon`) reached over IPC; ADR-003 decides what bmac uses.

The full component list, with license, source link and obligation per row, is in
[docs/upstream/licenses.md](../upstream/licenses.md). Findings that change the options below:

1. **The core's main repos carry no license.** `mcpelauncher-client`, `mcpelauncher-core`, `mcpelauncher-common`,
   `libc-shim`, `minecraft-imported-symbols` and `mcpelauncher-webview` have no LICENSE file and no license headers at the
   commits upstream pins. Only the manifest repo has GPL-3.0 (minecraft-linux/mcpelauncher-manifest @ `fb58aa2` `LICENSE`).
   Everyone, including the bedrock-mc fork's release notes, treats the whole as GPL-3.0, but the grant is implied, not written.
2. **FMOD is proprietary.** `mcpelauncher-mac-bin` ships `libfmod.dylib` with no license text. The FMOD EULA grants free
   use only for non-commercial products, "distributed as integrated into a Product only", "not distributed as part of a
   game engine or tool set", with a credit line (minecraft-linux/mcpelauncher-linux-bin @ `4eddeb0`, `FMod License.txt`).
   The core can run without it (`--disable-fmod`, falling back to the game's own Android FMOD through SDL3 audio).
3. **The ES 3.1 graphics bundle has no public recipe.** For game 1.26.10+ the client loads
   `Contents/Frameworks/mvk-angle/libEGL.dylib` and `MoltenVK_icd.json`, but no upstream CI builds that folder. ANGLE is
   BSD-3-Clause and MoltenVK Apache-2.0, each with many third-party notices.
4. **Upstream does not sign or notarize.** macos-builder @ `3b132e6` has no `codesign` or `notarytool` step; the
   bedrock-mc fork tells users to run `codesign --force --sign -` (ad-hoc) on the client
   (bedrock-mc/mcpelauncher-manifest @ `ecc69c3`, `scripts/README-release.md`). Nobody has shown the core running under
   the hardened runtime.
5. **The launcher's own dependencies are all permissive or weak copyleft.** 198 shipped Rust crates (MIT, Apache-2.0,
   BSD, Zlib, Unicode-3.0, Unlicense, CC0-1.0/MIT-0, 0BSD, four MPL-2.0) and 82 npm packages (80 MIT, 1 Apache-2.0 OR MIT, 1 0BSD). None is
   GPL or LGPL, so they do not constrain the launcher license.

ADR-001 and ADR-003 are not merged. This ADR uses upstream defaults; Consequences lists what to re-check.

## Options

### A. Launcher license

What the FSF says about a program that runs a GPL program as a separate process
(gnu.org/licenses/gpl-faq.html, accessed 2026-12-17):

- `#MereAggregation`: an aggregate of separate programs on the same media is allowed "even when the licenses of the
  other software are nonfree or GPL-incompatible". "[P]ipes, sockets and command-line arguments are communication
  mechanisms normally used between two separate programs", but "if the semantics of the communication are intimate
  enough, exchanging complex internal data structures, that too could be a basis to consider the two parts as combined".
- `#GPLPlugins`: fork and exec without "intimate communication" keeps the two separate; sharing complex data
  structures can make them one program.
- `#GPLInProprietarySystem`: GPL software can ship alongside non-GPL software if they "communicate at arms length",
  and the distributor must make clear which part is the free program.
- `#AggregateContainers`: putting both in one container (here: one `.app`) does not change the analysis.

So under any option below the core stays GPL-3.0 and its source must be offered with every binary that bmac ships.
What differs is the launcher's own code.

| | A1. Permissive (MIT, Apache-2.0, or `MIT OR Apache-2.0`) | A2. GPL-3.0 | A3. No license (today) |
|---|---|---|---|
| Others may | use, modify, redistribute, include in closed products, with notice | use, modify, redistribute; derivatives must stay GPL-3.0 with source | view and fork on GitHub only (GitHub ToS D.5, github/docs @ `de34d5d`); nothing else ("no permission ... to use, modify, or share", choosealicense.com/no-permission, accessed 2026-12-17) |
| Relation to the GPL core | Aggregate; relies on the arms-length boundary staying simple (exec, arguments, logs) | No boundary question: launcher and core could even be combined later without a license problem | Aggregate, as A1 |
| Compatible with the launcher's deps | Yes (all are permissive or MPL-2.0) | Yes. Apache-2.0 is "compatible with version 3 of the GNU GPL"; MPL-2.0 section 3.3 gives "indirect compatibility" (gnu.org/licenses/license-list.html `#apache2`, `#MPL-2.0`, accessed 2026-12-17) | n/a |
| Contributions | Inbound license follows the repo license (GitHub ToS D.6) | same | No license notice, so D.6 gives no inbound grant; outside contributions are legally awkward |
| Distribution of signed builds | Fine | Fine; launcher source offer needed as well | Only Nasir can distribute; users get a binary they may not redistribute |
| Matches | Tauri (`tauri` 2.12.7 declares `Apache-2.0 OR MIT` in its Cargo metadata), most Rust crates | upstream's GPL-3.0 UIs (mcpelauncher-ui-qt, msa-ui-qt, x-signin-ui-qt) | the current README |
| Can be changed later | Re-licensing is easy while Nasir is the only author | Same while sole author; hard once there are GPL contributions | Must be decided before accepting outside code |

A2 makes the arms-length point matter less, since launcher and core would both be GPL-3.0. It
matters most for A1 and A3: if bmac later drives the core through a rich protocol (for example the bedrock-mc
`--agent-socket` JSON control socket, B `README.md`), the FAQ's "intimate enough" caveat becomes the question.

### B. What to ship

| | B1. Source only | B2. Signed launcher, core fetched or built later | B3. Signed `.app` with core, ANGLE, MoltenVK (M6 as planned) |
|---|---|---|---|
| User experience | Build from source; needs Xcode CLT, Homebrew, Rust, pnpm | One download, then a second step for the core | One download |
| GPL source offer | Not needed (no binaries) | Needed if bmac hosts prebuilt core binaries; not if the user builds the core | Needed for every release (GPL-3.0 section 6; FAQ `#SourceAndBinaryOnDifferentSites`: source "available for as long as you distribute the object code") |
| Notices | In the repo | For the launcher and its deps | For everything in licenses.md sections 1, 3, 4 |
| FMOD | Not distributed by bmac | If the core download includes it, same as B3 | Either ship `libfmod.dylib` under the FMOD EULA limits, or leave it out and start the core with `--disable-fmod` |
| Needs Developer ID | No | Yes | Yes |
| Core license gap (Context 1) | Not bmac's problem | Matters if bmac hosts core binaries | Matters |

### C. Signing and notarization needs (for B2 and B3)

| Need | What it means for bmac | Source |
|---|---|---|
| Apple Developer Program, Developer ID Application certificate | Only the Account Holder can create Developer ID certificates; up to five per type. Tauri's guide gives the paid program as 99 USD a year | developer.apple.com/help/account/certificates/create-developer-id-certificates/ ; v2.tauri.app/distribute/sign/macos/ (tauri-docs @ `330a292`, `distribute/Sign/macos.mdx`) |
| Notarization is required | Software distributed with Developer ID since macOS 10.15 must be notarized. Requirements: every executable signed, Developer ID certificate, hardened runtime, secure timestamp, no `get-task-allow`, well-formed entitlements | developer.apple.com/documentation/security/notarizing-macos-software-before-distribution |
| Hardened runtime | Tauri passes `--options runtime` to every executable when `bundle.macOS.hardenedRuntime` is true, which is the default | developer.apple.com/documentation/security/hardened-runtime ; tauri @ `9319e53` `crates/tauri-utils/src/config.rs` line 658, `crates/tauri-bundler/src/bundle/macos/sign.rs` line 68 |
| `notarytool` | `xcrun notarytool submit` on a ZIP, DMG or pkg, then staple. Tauri runs it when `APPLE_API_ISSUER`/`APPLE_API_KEY`/`APPLE_API_KEY_PATH` or `APPLE_ID`/`APPLE_PASSWORD`/`APPLE_TEAM_ID` are set | developer.apple.com/documentation/security/customizing-the-notarization-workflow ; v2.tauri.app/distribute/sign/macos/ |
| Secure timestamp | Tauri does not pass `--timestamp`; `man codesign` says the default "may result in some but not all code signatures being timestamped". Check with `codesign -dvv` on every nested binary | developer.apple.com/documentation/security/resolving-common-notarization-issues ; tauri @ `9319e53` `crates/tauri-macos-sign/src/keychain.rs` lines 205-221 |
| Signing the core as a sidecar | `bundle.externalBin` copies `bmac-core-aarch64-apple-darwin` into `Contents/MacOS` and signs it before the app (inside out). **Tauri applies the one `entitlements` file to every target**, so the core's JIT entitlements would also land on the launcher unless a custom signing step re-signs the core alone | v2.tauri.app/develop/sidecar/ ; tauri @ `9319e53` `crates/tauri-bundler/src/bundle/macos/app.rs` lines 99-132, `sign.rs` lines 46-72 |
| Signing bundled dylibs | `bundle.macOS.frameworks` copies dylibs into `Contents/Frameworks` and signs them. ANGLE, MoltenVK, `libcrypto` and `libfmod` would all be re-signed with bmac's Team ID, so library validation passes without an exception. `bundle.macOS.files` and resources are copied but not signed one by one. The client finds `mvk-angle/` at `<MacOS>/../Frameworks/mvk-angle/`, which puts a JSON file inside a code directory; Apple's layout puts resources in `Contents/Resources`. Test with `codesign -vvv --deep --strict` | v2.tauri.app/distribute/macos-application-bundle/ ; developer.apple.com/documentation/bundleresources/placing-content-in-a-bundle ; mcpelauncher-client @ `7890498` `src/main.cpp` lines 251-259 |
| Android `.so` files from mac-bin (`libc.so`, `liblog.so`, ...) | ELF, not Mach-O, so codesign seals them as resources. Notary behaviour on ELF payloads not checked | licenses.md, mac-bin section |
| Entitlement: `com.apple.security.cs.allow-jit` | Likely required on the core. Its linker maps each library with `mmap(..., PROT_READ|PROT_WRITE|PROT_EXEC, MAP_PRIVATE|MAP_ANONYMOUS|MAP_JIT)` and toggles `pthread_jit_write_protect_np` on Apple arm64. Without the entitlement under the hardened runtime "calls using that flag return an error". Apple also says an app with it "can only create one memory region with the `MAP_JIT` flag set", and the linker reserves one region per loaded library: this must be measured | developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.allow-jit ; developer.apple.com/documentation/apple-silicon/porting-just-in-time-compilers-to-apple-silicon ; minecraft-linux/android_bionic @ `081b55b` `linker/linker_phdr.cpp` lines 541-559, 652-660 |
| Entitlement: `com.apple.security.cs.allow-unsigned-executable-memory` | Fallback if one `MAP_JIT` region is not enough: writable and executable memory "without the restrictions imposed by using the `MAP_JIT` flag". Apple warns it "exposes your app to common vulnerabilities" | developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.allow-unsigned-executable-memory |
| Entitlement: `com.apple.security.cs.disable-library-validation` | Not needed if every bundled dylib is re-signed with bmac's Team ID. Needed if the core may load dylibs signed by others (for example a user-chosen ANGLE through `MCPELAUNCHER_ANGLE_DIR`, bedrock-mc release client-v0.1.3). Gatekeeper runs extra checks on apps that disable it | developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.disable-library-validation |
| Entitlements to avoid | `com.apple.security.cs.disable-executable-page-protection` ("an extreme entitlement"); `com.apple.security.cs.jit-write-allowlist` (it disables `pthread_jit_write_protect_np`, which the linker calls); `com.apple.security.cs.allow-dyld-environment-variables` (the client sets `VK_ICD_FILENAMES` and `ANGLE_DEFAULT_PLATFORM`, not `DYLD_*`) | developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.disable-executable-page-protection ; the porting-JIT page above ; developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.allow-dyld-environment-variables |
| Where entitlements live | Only on executables; dylibs inherit the host's. So the core binary carries them, and the Tauri launcher should carry none of the JIT ones | developer.apple.com/documentation/security/hardened-runtime |
| Ad-hoc signing (B1 or a dev build) | `"signingIdentity": "-"` signs without an Apple identity; users still have to allow the app in Privacy & Security | v2.tauri.app/distribute/sign/macos/ ("Ad-Hoc Signing") |

### D. Game terms that apply to any option

From the Minecraft EULA and Usage Guidelines (minecraft.net/en-us/eula, minecraft.net/en-us/usage-guidelines, both
accessed 2026-12-17; interpretation is out of scope for this spike):

- Tools are allowed "as long as they do not seem official or approved by us, such as by using our logos".
- No redistribution of the game or game files; game downloads must "come from a source that we authorize".
- The Minecraft name only as a secondary, non-dominant element; no Minecraft logos; a prominent disclaimer like
  "NOT AN OFFICIAL MINECRAFT [PRODUCT]. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT".
- Commercial use is limited, and "commercial use" there covers sharing "regardless of whether you receive payment".

## Decision

Not decided. This spike lays out the options; Nasir chooses. Recommendation, for discussion:

1. **License (A):** A1, `MIT OR Apache-2.0`, the same pair Tauri uses and most of the Rust dependencies. It keeps the
   launcher open to contributions and leaves the core's GPL-3.0 untouched. Choose A2 instead if keeping every fork of
   the launcher open matters more than reuse. Either is better than A3 once the repo takes outside contributions.
   Keep the core boundary to exec, arguments, environment and log lines so the aggregate reading stays plain.
2. **Shipping (B):** B1 until three things are done, then B3: the core license gap is closed in writing with upstream
   (Context 1), FMOD is either accepted on its terms or left out with `--disable-fmod` proven to give working audio,
   and a release step produces the notices file and the core source archive for each build.
3. **Signing (C):** Developer ID, hardened runtime, notarization through Tauri, plus a post-bundle step that re-signs
   the core with its own entitlements. Start the core with `allow-jit` only and measure; add
   `allow-unsigned-executable-memory` only if the one-region limit bites. Re-sign all bundled dylibs and do not
   disable library validation.

## Consequences

Easy:

- With A1 or A2, the launcher can be shared and contributed to; the README license section and a LICENSE file follow
  from Nasir's choice (not part of this spike).
- The launcher's own Rust and npm dependencies need only a generated notices file; nothing in them forces a license.
- Tauri already signs sidecars and frameworks in the right order and runs `notarytool`.

Hard:

- B3 makes bmac a distributor of GPL-3.0 binaries: each release needs matching core source available for as long as
  the binary is offered, and the core's build must be reproducible from that source.
- Per-executable entitlements do not fit Tauri's single entitlements file; M6 needs its own signing step for the core.
- `allow-jit` and possibly `allow-unsigned-executable-memory` weaken the hardened runtime for the core process.
- Shipping `libfmod.dylib` ties bmac to FMOD's non-commercial terms and its "not part of a tool set" clause.
- ANGLE and MoltenVK notices must come from the actual build, since the set of compiled third-party code depends on GN flags.

Re-check when the other spikes land:

- ADR-001: base (minecraft-linux or bedrock-mc) and its submodule SHAs; where `mvk-angle` (ANGLE with Vulkan, MoltenVK,
  Vulkan loader) comes from and which ANGLE `third_party` code it contains; whether libpng, libzip and OpenSSL are linked
  statically or bundled; whether game audio works with `--disable-fmod` on 1.26.x.
- ADR-003: which sign-in components bmac runs (msa-daemon is MIT; msa-ui-qt and x-signin-ui-qt are GPL-3.0;
  mcpelauncher-webview has no license and pulls in Qt WebEngine).
- ADR-002 / M3: whether Google Play components (google-play-api, Apache-2.0) are bundled.
- M6, before the first signed release: run the core under the hardened runtime with the chosen entitlements and load
  a 1.26.x game; `codesign -vvv --deep --strict` and `codesign -dvv` (timestamps) on the whole bundle; notarize a test build.

## Questions for Nasir

1. Launcher license: A1 permissive (MIT, Apache-2.0, or both), A2 GPL-3.0, or stay A3 for now?
2. Shipping: source-only (B1), launcher-only signed build (B2), or the full signed `.app` (B3)? This is PLAN decision 1.
3. Apple Developer Program: under an individual or an organisation membership? Who holds the Account Holder role that creates the Developer ID certificate?
4. Core license gap: may we ask the upstream maintainers to add a GPL-3.0 LICENSE file to `mcpelauncher-client`, `mcpelauncher-core`, `mcpelauncher-common`, `libc-shim` and `mcpelauncher-webview` before bmac ships core binaries, or is the manifest's GPL-3.0 enough for you?
5. FMOD: ship `libfmod.dylib` under the FMOD EULA (non-commercial only, project registration, credit line, and the open question whether a launcher counts as a "tool set"), or leave it out and rely on `--disable-fmod` once audio is proven?
6. Will bmac ever take money in any form (paid builds, donations, sponsorship)? It changes the FMOD grant and the Minecraft guidelines' commercial-use rules.
7. Source offer for the core: is a tagged release in `Riftal-Games/bmac-core` with the source archive, linked from each bmac release, acceptable?
8. Do you accept `allow-jit`, and if needed `allow-unsigned-executable-memory`, on the core executable?
9. Should users be able to point the core at their own ANGLE build? That needs `disable-library-validation`.
10. Who signs and notarizes: CI with an App Store Connect API key stored as a secret, or only you, locally?
11. Where should the Minecraft disclaimer appear (About window, README, release page), and do you confirm no Minecraft name as the main title and no Minecraft icons?
