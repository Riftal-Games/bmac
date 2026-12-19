# M1 developer setup: fill the launch-files folder for 1.26.71.1

Dev only. T-055's `bmac launch` needs seven files beyond the engine and the game version to start 1.26.71.1. This
page puts them in place on a developer's own Mac from copies that already exist there. How players will get them is
open in [ADR-015](../decisions/ADR-015-launch-files-delivery.md).

- **Run these steps only with Nasir's go-ahead.** He allowed the local test copies on his Mac on 2026-12-19. For any
  other Mac, or for a fallback that downloads or builds something, ask first.
- **Nothing here goes into a repository.** The files stay in `<data dir>`. Never commit them, attach them to an
  issue, or paste them anywhere (hard rule 1).
- Nothing on this page downloads or builds anything. Where a copy is missing, the fallback names what it would take.

`<data dir>` is `~/Library/Application Support/bmac`. `<scratch>` is the scratch area the S-10 to S-14 spikes worked
in, which a reboot or cleanup may clear.

## Before you start

- The engine is built at the `core.lock` pin (`just core`).
- 1.26.71.1 is installed through bmac. 1.26.0.2 is too, from S-11, as the source of the one library step 4
  copies; the launch itself does not need it installed. If `<data dir>/versions/1.26.0.2` is missing, stop and ask:
  fetching only that library is T-086.
- Set two variables in your shell:

  ```bash
  DATA="$HOME/Library/Application Support/bmac"
  LF="$DATA/launch-files"
  mkdir -p "$LF/mvk-angle" "$LF/mods/patches" "$LF/substitutes/1.26.0.2"
  ```

## Where each copy came from

| File | Spike and source | Copy to take, first that exists |
|---|---|---|
| `mvk-angle/` (4 files) | S-10: copied from the installed upstream launcher app (`CFBundleVersion` 0.2.565), `Contents/Frameworks/mvk-angle/` (latest-release.md, "The MoltenVK set") | 1. `<scratch>/S-10/up-fix/Frameworks/mvk-angle/` 2. `/Applications/Minecraft Bedrock Launcher.app/Contents/Frameworks/mvk-angle/`. If neither exists, upstream's `mvk-angle.zip` is a download: ask |
| `mods/libmcpelauncher-updates.so` | S-11: built from mcpelauncher-updates pull request 4 head `145560d` with the window widened, validation and PairIP bridge off (ADR-015, section 2). S-13 and S-14 ran the same file | 1. `<scratch>/S-11/mod/build-s11/` 2. `<scratch>/S-11/mods-pf1.9.5/` 3. any `<scratch>/S-14/runs/*/data/mods/`. If none exists, rebuild as ADR-015 section 2 says, which needs a source clone and the Android NDK: ask. Never use upstream's prebuilt release |
| `mods/patches/libPlayFabMultiplayer.so` | S-11: Microsoft's PlayFab v1.9.5 Android release zip, entry `bin/arm64-v8a/libPlayFabMultiplayer.so` (latest-release-run.md, "Downloads") | 1. `<scratch>/S-11/dl/playfab-1.9.5/bin/arm64-v8a/` 2. `<scratch>/S-11/mods-pf1.9.5/patches/`. If neither exists, the zip is a download: ask |
| `substitutes/1.26.0.2/libmaesdk.so` | S-11: `bmac versions download 1.26.0.2`, file `lib/arm64-v8a/libmaesdk.so` | `<data dir>/versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so`. If it does not exist, stop and ask |

## Steps

1. **Graphics set.** Copy the four files from the first source in the table that exists. With the upstream app,
   for example:

   ```bash
   FW="/Applications/Minecraft Bedrock Launcher.app/Contents/Frameworks/mvk-angle"
   cp "$FW/libEGL.dylib" "$FW/libGLESv2.dylib" "$FW/libMoltenVK.dylib" "$FW/MoltenVK_icd.json" "$LF/mvk-angle/"
   ```

   Only copy from the app. Never run anything from it.

2. **Mod.** Copy `libmcpelauncher-updates.so` from the first source in the table that exists into `"$LF/mods/"`.

3. **PlayFab.** Copy `libPlayFabMultiplayer.so` from the first source in the table that exists into
   `"$LF/mods/patches/"`.

4. **libmaesdk.** Copy, never move, 1.26.0.2's library into the substitutes folder. The launch links it from there,
   so it needs no installed 1.26.0.2 and survives that version's removal:

   ```bash
   cp "$DATA/versions/1.26.0.2/lib/arm64-v8a/libmaesdk.so" "$LF/substitutes/1.26.0.2/"
   ```

5. **No stray patch folder.** The mod would copy the libraries in `mods/patches/v1.26.0.2/` into the game folder,
   so T-055 refuses to start while it exists. Expect this to print nothing:

   ```bash
   ls -d "$LF/mods/patches/v1.26.0.2" 2>/dev/null
   ```

6. **Check every file.** Run this from `$DATA`:

   ```bash
   cd "$DATA" && shasum -a 256 -c <<'EOF'
   790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e  launch-files/mvk-angle/libEGL.dylib
   0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92  launch-files/mvk-angle/libGLESv2.dylib
   6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487  launch-files/mvk-angle/libMoltenVK.dylib
   578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466  launch-files/mvk-angle/MoltenVK_icd.json
   a8dc3c489573ed2683d7ef1aa379249a26a926375cc8754d03c4306f6944858e  launch-files/mods/libmcpelauncher-updates.so
   09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab  launch-files/mods/patches/libPlayFabMultiplayer.so
   2f0c734b3596758303b5bc884c02cc85b659ac97a173470b4add83a757291c87  launch-files/substitutes/1.26.0.2/libmaesdk.so
   EOF
   ```

   Expected: seven lines ending in `OK`. The mod's hash is that of S-11's build. A rebuilt mod gives another hash:
   record the new one beside the build, and do not take the mismatch as a fault. Any other mismatch means a
   different file: stop and say which one.

7. **Sizes, for the record.**

   ```bash
   ls -l "$LF/mvk-angle" "$LF/mods" "$LF/mods/patches" "$LF/substitutes/1.26.0.2"
   ```

   Expected sizes in bytes: `libEGL.dylib` 239,664; `libGLESv2.dylib` 15,264,800; `libMoltenVK.dylib` 10,646,416;
   `MoltenVK_icd.json` 179; `libmcpelauncher-updates.so` 1,867,272; `libPlayFabMultiplayer.so` 37,265,208;
   `libmaesdk.so` 6,621,376.

## What to send back

The output of steps 5 to 7, and which source in the table each file came from. Remove any personal path or machine
name first.

## Undo

Move `<data dir>/launch-files/` to the Trash. Nothing else was changed. `versions/1.26.0.2` belongs to bmac's version
list, so remove it from bmac, not here; the launch does not read it once step 4 is done.
