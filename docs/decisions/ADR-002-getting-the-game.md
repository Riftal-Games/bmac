# ADR-002: How bmac gets a game version onto disk

Status: proposed
Date: 2026-12-17
Spike: S-2

Source keys such as `[ui]` and `[cli]` name a repo at a fixed commit. The full list is in the "Sources"
table of `docs/upstream/client-cli.md`; the extra keys this ADR uses are below. All repos were read
from shallow clones on 2026-12-17. No Google Play request was made and no game file or APK was fetched
for this spike.

| Key | Repo | Commit |
|---|---|---|
| ui | github.com/minecraft-linux/mcpelauncher-ui-qt, branch `ng` | `62fba0d760dcabcf8aa9b54e5539fc8d8fd140a9` |
| uim | github.com/minecraft-linux/mcpelauncher-ui-manifest, branch `ng` (default) | `2e9fdafd374127385158d714e24f29da36cf276a` |
| gpa | github.com/minecraft-linux/Google-Play-API (pinned by `uim`) | `873b957403ec9c8aa4c45a277c985a68ff1176bf` |
| sign | github.com/minecraft-linux/playdl-signin-ui-qt (pinned by `uim`) | `e51b73fa93497d8499cc8b77307335da6c5df5a4` |
| ext | github.com/minecraft-linux/mcpelauncher-extract (pinned by `uim`) | `365c00ffafd3ef798ec3d775e318c9cefddcf1a6` |
| apk | github.com/minecraft-linux/mcpelauncher-apkinfo (pinned by `uim` and `man`) | `b2f3760545450783771288144b56b3a2455b66e2` |
| vdb | github.com/minecraft-linux/mcpelauncher-versiondb, default branch | `8bdf2ca8710caaebb8c07a8461df08c7514df509` |
| mb | github.com/minecraft-linux/macos-builder, default branch | `3b132e6594adf3d21a48a04cda6ab214830fd992` |
| wiki | minecraft-linux.github.io `/faq/`, `/troubleshooting/` | accessed 2026-12-17 |

The macOS app is built from the `ng` branches of both manifests ([mb] `.github/workflows/main.yml:12,18`).
`[ui]` at `qt6` (the repo's GitHub default, `3f955bf5`) differs in the files read only in the version-list
URL and in Rosetta ABI handling; this ADR follows `ng`.

## Context

bmac must put a game version on disk in the layout `mcpelauncher-client -dg` expects
(`docs/upstream/client-cli.md`, "The game folder"). M1 only registers a folder the user already has. M3
must decide how a user gets one: import something they have, or download it from their own Google Play
account the way the upstream Qt launcher does. Downloading touches a Google account, so the account and
terms-of-service risk has to be known before M3 is planned.

### How upstream gets the game

**1. Version list.** The UI downloads `versions.<abi>.json.min` from the versiondb repo, one file per ABI
it supports (`arm64-v8a` on Apple silicon). Each entry is `[versionCode, versionName, isBeta]`, with an
optional fourth value that marks a "roll forward" range of version codes. [ui] `archivalversionlist.cpp:60-70,108-124`.
If the download fails it uses the network cache, then a copy built into the binary. [ui] `archivalversionlist.cpp:78-99`;
[ui] `CMakeLists.txt:22-23,52-66`.

- Default base URL on `ng`: `https://raw.githubusercontent.com/minecraft-linux/mcpelauncher-versiondb/master`. [ui] `versionmanager.cpp:8-12`
- The macOS build sets it to `.../mcpelauncher-versiondb/HEAD` and embeds the versiondb at `HEAD`. [mb] `__main__.py:152-159`, `versionsdb.txt`, `versionsdbremote.txt`
- At [vdb] the arm64 list has 414 entries, 70 of them 1.26.x (1.26.0.2 to 1.26.71.1). [vdb] `versions.arm64-v8a.json.min`
- The newest version comes from Google Play itself: a `details` call for `com.mojang.minecraftpe`
  (or `com.mojang.minecrafttrialpe` in trial mode). [ui] `googleversionchannel.cpp:31-34,49-59`, `googleplayapi.cpp:25-40`

**2. Google sign-in.** A Qt WebEngine window opens Google's Android device-setup sign-in page
(`accounts.google.com/embedded/setup/v2/android?...`) and reads the `oauth_token` cookie after login.
[sign] `src/googleloginwindow.cpp:24,367`. Google-Play-API trades that token at
`https://android.clients.google.com/auth` (service `ac2dm`, app `com.google.android.gsf`,
`ACCESS_TOKEN=1`, `add_account=1`) for a long-lived account token, which it keeps.
[gpa] `lib/playapi/login.cpp:14-29,98-106,115-119`; [ui] `googleloginhelper.cpp:97-121`

**3. Device identity.** The UI presents itself to Google as an Android device. It generates a MAC address,
MEID and serial number once and stores them, runs an Android device check-in at
`https://android.clients.google.com/checkin`, uploads a device configuration and, when Google asks,
accepts the Play terms of service by calling `accept_tos` with no user step in that code path.
[ui] `googleloginhelper.cpp:60-83`, `googleplayapi.cpp:106-167`; [gpa] `lib/playapi/device_info.cpp:276-310`, `lib/playapi/checkin.cpp:135`, `include/playapi/api.h:58` (Play API base URL `https://android.clients.google.com/fdfe/`), `include/playapi/api.h:82` (`accept_tos`)

Correction (S-6): the shipped launcher never calls `generate_fields()`, and `updateDevice()` resets the profile after
the stored ids are loaded, so it sends no MAC address, MEID or serial number and a logging id of 0.
[ui] `googleloginhelper.cpp:55-57,138`. Details in ADR-006 and `docs/upstream/google-play.md`.

**4. Licence check.** "Verified licence" means Google's `delivery` call returned a download URL for the
package and version code. [ui] `googleplayapi.cpp:176-183`, `googleversionchannel.cpp:62-77`. Without it the UI
starts the client with `--free-only`, which refuses full builds. [ui] `gamelauncher.cpp:42-44`; [cli] `src/main.cpp:591-594`

**5. Download.** `delivery(package, versionCode)` returns the base APK URL, the split APK URLs
(`splitdeliverydata`, which carry the native libraries) and a download cookie. The UI fetches each with
user agent `AndroidDownloadManager/...` and that cookie into
`~/Library/Application Support/mcpelauncher/apks/temp-XXXXXX.apk`, deleted afterwards unless "keep APKs"
is on. When the version folder already exists it downloads only the splits. [ui] `googleapkdownloadtask.cpp:34-57,77-89,135-156,229-280`,
`qml/LauncherMain.qml:433-439,448-468`. No checksum is compared. [ui] `googleapkdownloadtask.cpp:77-227`

**6. APK extraction.** For each APK the UI reads the binary `AndroidManifest.xml` (package, versionCode,
versionName, split) and rejects mixed packages or version codes, and any package outside
`com.mojang.minecraftpe`, `com.mojang.minecrafttrialpe`, `com.mojang.minecraftedu`.
[ui] `apkextractiontask.cpp:55-90`, `qml/LauncherMain.qml:487-493`; [apk] `src/apkinfo.cpp:13-20`.
It keeps only these entries ([ext] `include/mcpelauncher/minecraft_extract_utils.h:19-39`):

| In the APK | Written to |
|---|---|
| `assets/...` | `assets/...` |
| `res/raw/...` | `assets/...` |
| `res/drawable-xxxhdpi-v4/icon.png` | `assets/icon.png` |
| `lib/...` | `lib/...` |
| `AndroidManifest.xml` (base APK only in the UI) | `AndroidManifest.xml` |

It extracts into `versions/temp-XXXXXX`, checks that `lib/<abi>/libminecraftpe.so` exists for an ABI this
Mac can run, then moves or merges the folder to `~/Library/Application Support/mcpelauncher/versions/<versionName>`
and records it in `versions/versions.ini`. [ui] `apkextractiontask.cpp:92-151`, `versionmanager.cpp:13,60-127`.
The command-line tool `mcpelauncher-extract <apk> [<apk>+] <dest>` applies the same filter, but also keeps the
manifest of every split, so the last APK's manifest wins. [ext] `src/main.cpp:37-62`

**7. Where the Google tokens live.** The UI uses the default `QSettings` of organisation
`Minecraft Linux Launcher` (domain `mrarm.io`), application `Minecraft Linux Launcher UI`. [ui] `main.cpp:63-65`

| What | Where | Protection | Source |
|---|---|---|---|
| Account e-mail, user id, account token | `QSettings` group `googlelogin` (`identifier`, `userId`, `token`, `encrypted`) | Encrypted with the key below | [ui] `googleloginhelper.cpp:30-53,113-119` |
| Encryption key | `QSettings` value `key`, in the same store, unless the user typed a password in the sign-in window | None | [ui] `googleloginhelper.cpp:17,100-105` |
| Per-service auth cookies | `<Qt CacheLocation>/playapi_token_cache.conf` | Encrypted with the same key | [ui] `googleloginhelper.cpp:12-14,106-107`, `encrypted_file_login_cache.cpp:9-59` |
| Device check-in (`android_id`, `security_token`), `device_config_token`, `toc_cookie`, generated device ids | `QSettings` groups `checkin_2025_09_*`, `playapi`, `device_state` | None | [ui] `googleplayapi.cpp:42-94`, `googleloginhelper.cpp:60-83` |

The cipher is AES-256-CBC with key and IV from PBKDF2-HMAC-SHA1, 1000 rounds, no salt. [ui] `encryption.cpp:6-25`.
With no password, the key sits next to the data it protects, so at rest this is equivalent to plain text.

On Linux these stores are under `~/.config/Minecraft Linux Launcher`, `~/.local/share/Minecraft Linux Launcher`
and `~/.cache/Minecraft Linux Launcher` ([wiki] `/troubleshooting/`, "clearing the launcher UI data"). The exact
macOS files follow Qt's platform mapping (a preferences plist under `~/Library/Preferences` and a folder under
`~/Library/Caches`); this spike did not look at them, because doing so means opening a store that holds tokens.

**8. Upstream's position on APK import.** The UI's "Import .apk" button works only when a Google account is
signed in and the licence is verified, or in trial mode, or in builds without the licence check.
[ui] `qml/LauncherSettingsVersions.qml:247-249`. The macOS build turns the licence check on.
[mb] `__main__.py:161` (`-DLAUNCHER_ENABLE_GOOGLE_PLAY_LICENCE_CHECK=ON`). The FAQ answers "Can I play with an APK?"
with "No, this would allow piracy which is forbidden in this project." [wiki] `/faq/`

**Licences of the pieces involved** (for ADR-005, not decided here): `mcpelauncher-ui-qt` is GPL-3.0,
`Google-Play-API` is Apache-2.0, `mcpelauncher-extract`, `mcpelauncher-apkinfo` and `playdl-signin-ui-qt`
are MIT. [ui] `LICENSE`; [gpa] `LICENSE`; [ext] `LICENSE`; [apk] `LICENSE`; [sign] `LICENSE`. `mcpelauncher-versiondb` has no
licence file at [vdb].

## Options

No option was built or measured in this spike; they are compared on the upstream evidence above.

**A. Register a version folder the user already has.** For example one the upstream launcher downloaded
to `~/Library/Application Support/mcpelauncher/versions/<name>`. bmac validates the layout from
`docs/upstream/client-cli.md` and records the path (or copies the folder). No network, no account, no
extraction. The ownership check is the one upstream already did when it downloaded the folder. Needs
upstream's launcher (or another source) once per version. This is also the M1 flow.

**B. Import APK files the user already has** (a base APK plus its split APKs). `launcher-core` applies the
filter in step 6 with a Rust zip reader. The filter is a five-line rule; the code it comes from is MIT at [ext]
(subject to ADR-005, flagged for Nasir). Open point for ADR-005: whether reimplementing it in bmac raises any
licence question. Open point: bmac cannot check that the user owns the game.
Upstream refuses to offer this without a verified Google Play licence (step 8).

**C. Download from the user's own Google Play account inside bmac.** Same flow as steps 2 to 6, either by
running Google-Play-API as a separate helper or by porting it. Technically proven: upstream ships this.
Costs and risks:

- bmac would present itself to Google as an Android device with made-up hardware ids (step 3).
- Upstream's code accepts the Play terms of service for the user with no user step (step 3).
- It holds a long-lived Google account token (step 2). bmac would have to keep it in the Keychain (PLAN M4
  rule), unlike upstream's settings file.
- Upstream's troubleshooting page lists sign-in failures that need workarounds: "MissingDroidGuard" and
  accounts that need a parent's approval. [wiki] `/troubleshooting/`
- Agents cannot test it: CLAUDE.md forbids agents from handling credentials, so every run needs Nasir.

**D. Tell the user to download with the upstream Qt launcher, then use A.** Zero new code beyond A; the
user installs a second launcher. PLAN.md already asks Nasir to do this for S-1.

## Decision

M3 install path, in order:

1. **Register an existing version folder (A, with D as the documented way to get one).** bmac also offers
   the folders it finds under `~/Library/Application Support/mcpelauncher/versions/`. This needs no account and
   no answer from Nasir.
2. **Import APK files (B)** only behind a Google Play licence check (question 2 below, answered 2026-12-23).
3. **Direct download from Google Play (C)** is technically sound: it is how upstream works today. The code
   involved is Apache-2.0 ([gpa]) and MIT ([sign], [ext], [apk]) at the cited commits; what that allows bmac
   to do is subject to ADR-005 and flagged for Nasir. It is not adopted for M3. The account and terms points below are
   Nasir's call. If he approves it, it gets its own ADR (helper process or port, Keychain storage, sign-in
   done by Nasir) before any code.

### Questions for Nasir

1. **Google terms and account risk (option C).** Downloading as upstream does means presenting a made-up
   Android device to Google, accepting the Play terms for the user in code, and holding a long-lived account
   token. Is that acceptable for your own account? For other users of bmac?
2. **APK import without a licence check (option B).** Upstream only allows APK import after a Google Play
   licence check and its FAQ calls APK play piracy. Should bmac import APKs at all, accept only version
   folders (option A), or import APKs only behind a Play licence check (which brings question 1 back)?
   Answer (Nasir, 2026-12-23): only behind a Play licence check. Importing a version folder (option A) stays without
   one.
   Added (Nasir, 2026-12-24): the APK files must also carry Minecraft's own signature (T-164), as the licence check
   does not show that they are genuine.
3. **Shared folder.** Should bmac read the upstream launcher's `versions/` folder in place, copy from it, or
   keep its own folder and data dir? Sharing the data dir also shares worlds and `options.txt`.
4. **Microsoft/Mojang terms.** Running the Android build on macOS through a compatibility layer is what this
   whole project does. Whether that fits the game's licence terms is outside this spike and not legal advice.
   Flagged, not answered.

## Consequences

- M1's version registry can follow `docs/upstream/client-cli.md`. It must check that
  `lib/arm64-v8a/libminecraftpe.so` exists itself: with `-dg` the client does not, and a missing file shows up
  only as exit code 51. [cli] `src/main.cpp:440-446,538-541`; [com] `include/mcpelauncher/path_helper.h:63-67`
- The version name and code live in the binary `AndroidManifest.xml`. Reading them in `launcher-core` needs
  an Android binary XML reader; the folder name is the fallback upstream also uses (`versions/<versionName>`).
  The client needs that file for game 1.26.10+ on macOS anyway (`docs/upstream/client-cli.md`).
- Option A has no network code, so M3's planned progress, resume and checksum work only applies once B or C
  is approved. Upstream itself compares no checksum on download (step 5), so a checksum would be bmac's own.
- Option B, if approved, keeps the split-APK rule from step 6: take `AndroidManifest.xml` from the base APK
  only (the one without a `split` attribute).
- Still to check: the exact macOS paths of the upstream UI's settings and cache stores (step 7), without
  reading their values.
