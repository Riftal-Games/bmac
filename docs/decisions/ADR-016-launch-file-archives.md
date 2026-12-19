# ADR-016: What the graphics and PlayFab archives hold and which hosts serve them

Flagged for Nasir (two questions at the end). Not legal advice.

Status: proposed
Date: 2026-12-19
Spike: S-16 (docs/tasks/S-16-launch-file-archives.md), following ADR-015 decisions 3 and 5

Both archives were downloaded once, with Nasir's go-ahead (task Log, 2026-12-19), each into its own new folder under
the worktree's ignored `target/`. They were read with `unzip`, `zipinfo` and `shasum` only. Nothing from them was
run, copied into the repo or into `<data dir>`. The copies in `<data dir>/launch-files/` were listed and hashed, not
changed. No game was started. Requests were anonymous `curl`, from one Mac, on 2026-12-19 around 15:00 UTC.

## Context

ADR-015 decided that bmac fetches upstream's `mvk-angle.zip` and Microsoft's PlayFab 1.9.5 zip by hash. T-080
(download) and T-081 (extract and check) need facts that ADR-015 did not have: the hosts a download touches,
whether they answer ranged requests, the entries of each zip, and whether the zip's four graphics files are the
files the recipe checks today. ADR-015's graphics row said the copies in use came from the installed upstream
launcher app and were "not byte-compared with the zip".

## Findings

### Hosts

| | `mvk-angle.zip` | PlayFab 1.9.5 Android zip |
|---|---|---|
| Release URL | `https://github.com/minecraft-linux/angle/releases/download/mvk-angle-exp1/mvk-angle.zip` | `https://github.com/PlayFab/PlayFabMultiplayer/releases/download/v1.9.5/Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip` |
| Hop 1 | `github.com`, `302`, `Content-Length: 0` | `github.com`, `302`, `Content-Length: 0` |
| Hop 2 (final) | `release-assets.githubusercontent.com`, path `/github-production-release-asset/230528611/daf3fd8b-6543-468f-9886-d733ad6711ce`, `200` | `release-assets.githubusercontent.com`, path `/github-production-release-asset/471106184/f5a0d0d1-5fac-4e35-897e-14fc161aaa7c`, `200` |
| Final `Content-Length` | 9464213 | 20552544 |
| Final `Content-Type` | `application/octet-stream` | `application/octet-stream` |
| Final `Accept-Ranges` | `bytes` | `bytes` |
| `Range: bytes=0-0` on the final host | `206`, `Content-Range: bytes 0-0/9464213`, `Content-Length: 1` | `206`, `Content-Range: bytes 0-0/20552544`, `Content-Length: 1` |
| Final `Last-Modified` | Tue, 24 Mar 2026 20:21:46 GMT | Mon, 17 Aug 2026 16:32:39 GMT |
| Release (GitHub API) | "mvk-angle", published 2026-03-24, not marked prerelease | "PlayFab Multiplayer C++ v1.9.5", published 2026-08-17 |
| Asset digest GitHub reports | `sha256:0749de0e…0a57e0` | `sha256:e70add39…221541` |

- The chain is one redirect for both (`curl -sIL`, and again with `-r 0-0`). The redirect's `Location` carries a
  signed query string, which is not recorded here. It is short-lived, so a resumed download has to start again from
  the `github.com` URL and send its `Range` header there. curl did exactly that for the `206` rows above, so the
  range survives the redirect.
- `github.com` answers the ranged request with the same `302`. Only the final host serves bytes.
- Only these two hosts were seen. GitHub has served release assets from other hosts in the past
  (`objects.githubusercontent.com`), and nothing here says which host it will pick tomorrow. The final host answers
  `HEAD` with `200`.
- One PlayFab transfer stalled for about two minutes before its first byte and then finished on its own with the
  right hash. T-080 wants a stall timeout and a retry.
- The asset digest in GitHub's release API equals the hash computed here for both. It is a second source for the
  expected hash, not something bmac needs at run time.

### The archives

```text
$ shasum -a 256 angle/mvk-angle.zip playfab/Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip
0749de0e49e9322228e36bcf1b22109f9b18e4de45072929816c862a950a57e0  angle/mvk-angle.zip
e70add39aac064af3f0d73844091d4ac60fea114256748ddd09e1e5ea0221541  playfab/Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip
$ stat -f '%z %N' angle/mvk-angle.zip playfab/Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip
9464213 angle/mvk-angle.zip
20552544 playfab/Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip
```

Both match ADR-015's "Release archives with known hashes". `unzip -t` reports no errors in either.

#### `mvk-angle.zip`: 7 entries, 26,151,522 bytes uncompressed

| Entry | Method | Compressed | Uncompressed | sha256 |
|---|---|---|---|---|
| `mvk-angle/` | stored | 0 | 0 | directory |
| `mvk-angle/libEGL.dylib` | deflate | 50,102 | 239,664 | `790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e` |
| `mvk-angle/libMoltenVK.dylib` | deflate | 3,240,408 | 10,646,416 | `6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487` |
| `__MACOSX/mvk-angle/._libMoltenVK.dylib` | deflate | 131 | 210 | not extracted by bmac |
| `mvk-angle/MoltenVK_icd.json` | deflate | 128 | 179 | `578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466` |
| `__MACOSX/mvk-angle/._MoltenVK_icd.json` | deflate | 162 | 253 | not extracted by bmac |
| `mvk-angle/libGLESv2.dylib` | deflate | 6,171,866 | 15,264,800 | `0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92` |

- The four files sit under `mvk-angle/`, the folder name bmac already uses.
- The two `__MACOSX/` entries are AppleDouble files holding extended attributes of whoever made the zip
  (`com.apple.quarantine`, `com.apple.provenance`). They are not part of the set, and T-081 skips them.
- Every file entry has the data-descriptor flag set ("extended local header: yes"), so sizes and CRCs are in the
  central directory, not in the local headers. An extractor has to read the central directory.
- The zip stores Unix modes: `0775` on the two ANGLE dylibs, `0755` on `libMoltenVK.dylib`, `0644` on the JSON file.

#### PlayFab 1.9.5 Android zip: 14 entries, 76,329,592 bytes uncompressed

| Entry | Method | Compressed | Uncompressed | sha256 |
|---|---|---|---|---|
| `bin/` | deflate | 2 | 0 | directory |
| `bin/arm64-v8a/` | deflate | 2 | 0 | directory |
| `bin/arm64-v8a/libPlayFabMultiplayer.so` | deflate | 8,953,322 | 37,265,208 | `09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab` |
| `bin/x86_64/` | deflate | 2 | 0 | directory |
| `bin/x86_64/libPlayFabMultiplayer.so` | deflate | 9,075,828 | 36,358,224 | not extracted by bmac |
| `aar/` | deflate | 2 | 0 | directory |
| `aar/PlayFabMultiplayer-full-release.aar` | deflate | 2,473,090 | 2,480,057 | not extracted by bmac |
| `aar/libHttpClient.Android-release.aar` | deflate | 20,463 | 20,633 | not extracted by bmac |
| `include/` | deflate | 2 | 0 | directory |
| `include/PFEntityKey.h` | deflate | 440 | 1,096 | not extracted by bmac |
| `include/PFLobby.h` | deflate | 17,896 | 155,341 | not extracted by bmac |
| `include/PFMatchmaking.h` | deflate | 5,572 | 32,177 | not extracted by bmac |
| `include/PFMultiplayer.h` | deflate | 3,726 | 14,850 | not extracted by bmac |
| `include/PFMultiplayerPal.h` | deflate | 440 | 2,006 | not extracted by bmac |

- The directory entries are deflated, with 2 compressed bytes each. An extractor that expects directories to be
  stored has to cope, or T-081 reads the one entry by name and ignores the rest.
- No data descriptors. The library entry's mode is `0644`.
- The library's hash equals the recipe's `PLAYFAB_SHA256` and the copy in `<data dir>/launch-files/mods/patches/`.

### The graphics files against the recipe

| File | In the zip | Recipe constant (`crates/launcher-core/src/launch/recipe.rs`) | Copy in `<data dir>/launch-files/mvk-angle/` | Equal |
|---|---|---|---|---|
| `libEGL.dylib` | `790a4553…f8010e`, 239,664 | `LIBEGL_SHA256`, same | same | yes |
| `libGLESv2.dylib` | `0450910c…49b0b92`, 15,264,800 | `LIBGLESV2_SHA256`, same | same | yes |
| `libMoltenVK.dylib` | `6979d03d…ae60487`, 10,646,416 | `LIBMOLTENVK_SHA256`, same | same | yes |
| `MoltenVK_icd.json` | `578ff08c…bbe466`, 179 | `MOLTENVK_ICD_SHA256`, same | same | yes |

The full hashes are in the entry table above. All four are byte for byte the set the recipe checks today and the
set every spike since S-10 ran with. So the installed upstream launcher's copies and the zip's are the same
files, the recipe's constants and sizes stay as they are, and the world-load check the task Log asks for "if the
zip graphics files differ" was not needed and not run.

### Licence files

- **`mvk-angle.zip`** has no licence, notice or readme entry. The release notes say only that `libEGL.dylib` is
  "from msedge" and that MoltenVK is from KhronosGroup/MoltenVK v1.4.1. ADR-015's licence facts for the set stand.
- **The PlayFab zip** has no licence, notice or readme entry at its top level or beside the library. The first
  lines of `include/PFMultiplayer.h` carry no licence header. The two `.aar` entries were not opened.
- **The repository's `LICENSE` at tag v1.9.5 does not exist.** Tag `v1.9.5` points at commit `abfd2a4`
  (2025-01-31), whose tree holds only `README.md` and `TraceScripts/`. The raw URL for `LICENSE` at that tag
  answers `404`.
- `LICENSE` is at the repository root on `main` only: MIT, "Copyright (c) Microsoft Corporation.", 1,074 bytes,
  sha256 `7df20dcdf9197e9945c14858d41c60f11b52b93e5b69e2b63416b874d598d322`. It was added on 2026-08-13 by commits
  `302b59e` ("Add MIT license") and `27f99a9` ("Use Microsoft copyright attribution"). That is four days before the
  v1.9.5 release was published (2026-08-17) and one day after the zip's entries were built (2026-08-12). GitHub's
  API reports the repository's licence as MIT.
- So "MIT per the repository" (ADR-015, latest-release-run.md) is true of the repository today, and the tag the
  1.9.5 release is cut from predates the licence file. Whether the MIT text covers the release binaries is not
  stated anywhere that was read. Question 1.

## Decision

For T-080 and T-081, from the facts above. Nothing here changes ADR-015.

1. The recipe's four graphics hashes and sizes stay. T-081 extracts `mvk-angle/libEGL.dylib`,
   `mvk-angle/libGLESv2.dylib`, `mvk-angle/libMoltenVK.dylib` and `mvk-angle/MoltenVK_icd.json` by exact entry name
   and checks each against the recipe. T-081 does not wait on a question about the set.
2. T-081 extracts `bin/arm64-v8a/libPlayFabMultiplayer.so` by exact entry name and checks it against
   `PLAYFAB_SHA256`. Every other entry of both zips is ignored, `__MACOSX/` included.
3. T-080 checks each archive's size and sha256 (the table in "The archives") before anything is extracted.
4. A resumed download re-requests the `github.com` URL with its `Range` header. The redirect target is never stored.

## Consequences

Easy:

- One redirect, one content host, ranged requests answered: both archives fit the existing download rules.
- Developers who copied the graphics set from the installed upstream launcher already have the files a fetch
  gives, so nothing on their Macs changes when T-081 lands.
- Extraction is five named entries, all deflate.

Hard:

- The final host is GitHub's choice and was observed once, from one network. If GitHub moves release assets to
  another host, the allowed-host list refuses the download until it is updated.
- The PlayFab release's licence rests on a file that is not in the release's own tag.
- Both URLs are release assets their owners can replace or delete. The hash check turns a replaced asset into a
  refusal, not into an unknown file.

## Allowed hosts for T-080

```text
github.com
release-assets.githubusercontent.com
```

Both over HTTPS only. `github.com` is used for the two release URLs above and answers `302`. Bytes come only from
`release-assets.githubusercontent.com`.

## Questions for Nasir

1. **The PlayFab licence.** The repository's MIT `LICENSE` is on `main` and is missing from the commit tag v1.9.5
   points at, and the zip carries no licence text. Fetching the zip from Microsoft's own release onto the player's
   Mac passes nothing through bmac, so ADR-015 decision 5 can go ahead as it is. Is showing the `main` MIT text as
   PlayFab's licence in bmac acceptable, or should bmac only link to the repository? This matters more if PlayFab is
   ever bundled (M6).
2. **A third host.** Should the allowed list also carry `objects.githubusercontent.com`, which GitHub used for
   release assets before and which was not seen here? Without it, a move back by GitHub stops the two downloads
   until bmac is updated. With it, bmac allows a host nobody observed serving these files.
