# Developer setup: fill the launch-files folder for 1.26.71.1

Dev only. `bmac launch` needs seven files beyond the engine and the game version to start 1.26.71.1. One command,
`bmac launch-files fetch`, downloads each of them from a fixed source and checks it by size and sha256 against the
launch recipe before it puts it in place. Where each file comes from is decided in
[ADR-015](../decisions/ADR-015-launch-files-delivery.md); the archives and their hosts are recorded in
[ADR-016](../decisions/ADR-016-launch-file-archives.md).

- **Any developer or agent may follow this page on their own Mac** (ADR-015 decision 6). The Google sign-in in
  step 2 is done by the person whose account it is, never by an agent.
- **Nothing here goes into a repository.** The files stay in `<data dir>`. Never commit them, attach them to an
  issue, or paste them anywhere (hard rule 1). `libmaesdk.so` is a game file under the Minecraft EULA.
- The graphics files come only from upstream's `mvk-angle.zip`, checked by hash, never copied from an installed
  upstream launcher (ADR-015 decision 6).

`<data dir>` is `~/Library/Application Support/bmac`. `just bmac` and `just dev` run debug builds, which read
`BMAC_DATA_DIR` (an absolute path) in its place. For a trial on an empty folder, set it once and run every
`just bmac` command and `just dev` of this page in that same shell:

```bash
export BMAC_DATA_DIR="$HOME/bmac-trial"
```

Keep that path short. The game's socket is `<data dir>/game-xdg/data/mcpelauncher/file_handler`, and a launch
refuses when that path passes macOS's limit of 103 bytes, so the data folder's own path may be at most 63 bytes. A
folder from `mktemp -d -t <name>` is too long.

The Google account is kept in the login Keychain, not in `<data dir>`, so it is the same account whichever data
folder is used. On a Mac where `BMAC_SIGN_IDENTITY` is not set (T-024), macOS may ask once to let the CLI read the
app's Keychain item.

## Before you start

- Homebrew `cmake`, `ninja` and `openssl@3`, for step 1.
- A Google account that owns Minecraft on Google Play, for step 2.
- A profile on 1.26.71.1, with that version installed through bmac, for step 4. The version's download needs
  step 2's sign-in; step 4 says how to get one if you have none.

## What the fetch downloads

| File under `<data dir>/launch-files/` | Comes from | Bytes | sha256 |
|---|---|---|---|
| `mvk-angle/libEGL.dylib` | `mvk-angle.zip`, release `mvk-angle-exp1` of github.com/minecraft-linux/angle | 239,664 | `790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e` |
| `mvk-angle/libGLESv2.dylib` | as above | 15,264,800 | `0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92` |
| `mvk-angle/libMoltenVK.dylib` | as above | 10,646,416 | `6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487` |
| `mvk-angle/MoltenVK_icd.json` | as above | 179 | `578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466` |
| `mods/libmcpelauncher-updates.so` | asset `libmcpelauncher-updates.so` of release `bmac-1` of github.com/Riftal-Games/mcpelauncher-updates, bmac's build of the compatibility mod (docs/upstream/compat-mod.md) | 1,002,672 | `e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b` |
| `mods/patches/libPlayFabMultiplayer.so` | entry `bin/arm64-v8a/libPlayFabMultiplayer.so` of `Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip`, Microsoft's release v1.9.5 of github.com/PlayFab/PlayFabMultiplayer | 37,265,208 | `09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab` |
| `substitutes/1.26.0.2/libmaesdk.so` | entry `lib/arm64-v8a/libmaesdk.so` of 1.26.0.2's `config.arm64_v8a` split (version code 972600002), on Google Play with your account | 6,621,376 | `2f0c734b3596758303b5bc884c02cc85b659ac97a173470b4add83a757291c87` |

The two zips are checked too before anything is taken out of them: `mvk-angle.zip` is 9,464,213 bytes with sha256
`0749de0e49e9322228e36bcf1b22109f9b18e4de45072929816c862a950a57e0`, the PlayFab zip 20,552,544 bytes with sha256
`e70add39aac064af3f0d73844091d4ac60fea114256748ddd09e1e5ea0221541`. Each zip is downloaded to
`<data dir>/downloads/.launch-files/` and deleted once its files are in place; the folder itself stays. 1.26.0.2 is not installed: only
`libmaesdk.so` is read out of its split, by ranged requests.

## Steps

1. **Build the engine.**

   ```bash
   just core
   ```

   Downloads bmac-core at the commit `core.lock` pins, from github.com/Riftal-Games/bmac-core, with its submodules,
   and builds it into `~/Library/Caches/bmac/core/<commit>/`. It fetches no launch file.

2. **Sign in to Google** with your own account that owns the game. Only the person who owns the account does this
   step, never an agent. Run `just dev` and press **Sign in** in the sidebar's corner. Google's own page opens in a
   separate window; sign in there yourself. The window closes by itself. Then quit the app and run:

   ```bash
   just bmac google status
   just bmac google setup
   ```

   Expected: `signed in`, then `device checked in` followed by `terms: accepted or not required`, or by
   `terms: Google asks you to accept the Google Play terms` and the terms text (step 3 says what to do then). The
   `libmaesdk.so` fetch needs this check-in, which the app may not have finished if it was quit straight after
   sign-in. The account and what Google assigns go into the login Keychain; nothing is downloaded into
   `<data dir>`.

3. **Fetch the launch files.**

   ```bash
   just bmac launch-files fetch
   ```

   Downloads, in this order: the PlayFab 1.9.5 zip from Microsoft's GitHub release (20.6 MB), upstream's
   `mvk-angle.zip` from minecraft-linux/angle's GitHub release (9.5 MB), the compatibility mod from the
   Riftal-Games release `bmac-1` (1.0 MB), then 1.26.0.2's `libmaesdk.so` from Google Play through your account
   (6.6 MB). It prints a progress line per file, then `ready`. A file already in place and matching is not fetched
   again, and any other file at a recipe's path is replaced, so a folder filled another way is brought to the
   recipe's builds.

   - `a Google sign-in is needed for the rest of the launch files: …` and exit 1: the public files are in place;
     do step 2, then run the fetch again.
   - `… Google asks for its terms to be accepted`: bmac never accepts them for you. Only the person who owns the
     account reads and accepts them, never an agent, as with the sign-in: `just bmac google terms` prints them,
     and the owner accepts them in the app or with `just bmac google terms --accept`, or stops here.
   - Any other failure names the file and the reason. Run the fetch again once; an interrupted zip download resumes.
     If it fails twice, stop and send back the output.

4. **Check that the game can start.** `just bmac profiles list` prints one tab-separated line per profile: id, name
   and version. Take the id of one on 1.26.71.1:

   ```bash
   just bmac profiles list
   just bmac launch <id> --check
   ```

   Expected: `ready`. If no profile is on 1.26.71.1, download the version from Google Play through your account
   (this also fetches any launch file that is still missing) and make a profile:

   ```bash
   just bmac versions download 1.26.71.1
   just bmac profiles create "1.26.71.1" --version 1.26.71.1
   ```

   `profiles create` prints the new profile's line, id first. Run `just bmac launch <id> --check` with that id.

   If `--check` says `launch-files/mods/patches/v1.26.0.2 exists`, an older setup left that folder: move it to the
   Trash and check again. The fetch never writes it.

## Check the files by hand (optional)

The fetch has already checked every file against the recipe. To see it yourself, from `<data dir>`:

```bash
cd "${BMAC_DATA_DIR:-$HOME/Library/Application Support/bmac}" && shasum -a 256 -c <<'EOF'
790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e  launch-files/mvk-angle/libEGL.dylib
0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92  launch-files/mvk-angle/libGLESv2.dylib
6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487  launch-files/mvk-angle/libMoltenVK.dylib
578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466  launch-files/mvk-angle/MoltenVK_icd.json
e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b  launch-files/mods/libmcpelauncher-updates.so
09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab  launch-files/mods/patches/libPlayFabMultiplayer.so
2f0c734b3596758303b5bc884c02cc85b659ac97a173470b4add83a757291c87  launch-files/substitutes/1.26.0.2/libmaesdk.so
EOF
```

Expected: seven lines ending in `OK`.

## What to send back

The output of steps 3 and 4, and of the optional check if you ran it. Remove any personal path, e-mail or machine
name first.

## Undo

- Move `<data dir>/launch-files/` and `<data dir>/downloads/.launch-files/` to the Trash. The second always stays
  after a fetch, empty or holding an interrupted zip's `.part`. For a trial with `BMAC_DATA_DIR`, move that whole
  folder to the Trash instead.
- A profile and version made in step 4: delete the profile with `just bmac profiles delete <id>` (the last profile
  is never deleted), and the version with `just bmac versions delete 1.26.71.1`. That deletes its 1.2 GB for good,
  not to the Trash, and is refused while a game runs.
- The engine build: only if step 1 built it for this page, move `~/Library/Caches/bmac/core/<commit>/` to the
  Trash. Other worktrees on the same Mac share that cache.
- Only if you signed in for this page: `just bmac google sign-out`, which deletes every Google item bmac keeps in
  the Keychain. Google lists bmac as an "Android" device in your account's device list; remove it there if you
  want.
