# Adding a new Minecraft release

What to do, in order, when a new release such as 1.27 comes out, until bmac plays it. The order finds a blocker as
early as it can: the file checks in step 4 take half a minute and start no game, and nothing is published before a
world has loaded.

| Step | Who | Starts the game |
|---|---|---|
| 1. Download the version | **Nasir only** | No |
| 2. See what upstream has done | Anyone | No |
| 3. Set up a work folder | Anyone | No |
| 4. Check the files | Anyone | No |
| 5. Move the mod's version bound | Anyone | No |
| 6. Add the recipe | Anyone | No |
| 7. First launch | Anyone | Yes |
| 8. Load a world | Anyone | Yes |
| 9. Java methods the engine lacks | Anyone | Yes |
| 10. Lines that name damaged game files | Anyone | Yes |
| 11. Release it | Anyone; **Nasir** approves the public parts | Yes |

**Only Nasir** can sign in to Google and accept Google Play's terms, download a version with his account, enrol in the
beta programme, sign in to Xbox, and decide questions about terms. bmac waits for the release and tests no 1.27 beta
(Nasir, 2026-12-23), so the enrolment is needed only if he changes that. Decision 1 of
[ADR-015](../decisions/ADR-015-launch-files-delivery.md) accepts the replaced libraries for 1.26.71.1 by name: ask him
whether that covers the new release.

The commands are for zsh or bash, from the root of a bmac worktree. Steps 5, 6 and 11 and any engine fix change code, so
each needs a task. Every command was run on 1.26.71.1's files unless its step says otherwise; the last section lists
what was not.

**Needed on the Mac:**

- What `just bmac` needs: the README's "Development" list, and Xcode's command line tools for `xcrun`.
- For the engine (step 3): Homebrew's `cmake`, `ninja` and `openssl@3`. See [core-build.md](core-build.md).
- For the mod (step 5): Android NDK 27.1.12297006, exactly that version, at
  `~/Library/Android/sdk/ndk/27.1.12297006`, where Android Studio's SDK manager puts it. The mod's build script refuses
  any other version. See [compat-mod.md](compat-mod.md) "Build".

**From step 3 on, the game and bmac run on a copy.** Use `trybmac` and `trysmoke` there, never `just bmac`, which works
on the real data folder. Both exist only in a shell that has loaded the work folder's `env.sh`, which is the first line
of every block. Without it they stop with `command not found`. bmac's own messages name the real side: for
`run "just core"` use `in_work scripts/fetch-core.sh`, and for `run "bmac launch-files fetch"` go back to step 5.

## 1. Download the version (Nasir only)

```sh
just bmac versions remote --all | head -5
just bmac versions check 1.27.0.1
just bmac versions download 1.27.0.1
```

`1.27.0.1` stands for the new version's name on this page.

- **Good:** the first command lists the version as `release`. `out-of-range` beside it is right: it has no recipe yet.
  Note the version code in the second column. `check` prints `licensed: yes`, and `download` ends with the folder's
  path. For 1.26.71.1 that was 12 files, 1065 MB.
- **If not listed:** the list is upstream's and can be behind Google Play. Wait for it; there is no other way in.
- The app cannot do this step, as it offers only versions with a recipe.
- From: [latest-release.md](latest-release.md) "The download", ADR-002, T-073.

## 2. See what upstream has done

While the download runs:

```sh
git ls-remote https://github.com/minecraft-linux/mcpelauncher-manifest refs/heads/ng
git ls-remote --tags https://github.com/minecraft-linux/mcpelauncher-updates
git ls-remote https://github.com/minecraft-linux/mcpelauncher-updates refs/heads/main refs/pull/4/head
for repo in mcpelauncher-core libc-shim mcpelauncher-client; do
  git ls-remote "https://github.com/minecraft-linux/$repo" refs/heads/master
done
```

- **Nothing new** is what 2026-12-23 gave:

  | Repository | What | Commit |
  |---|---|---|
  | mcpelauncher-manifest | `ng` | `961461ed` |
  | mcpelauncher-updates | `main`, and the newest tag, `v27.0.22` | `72ea6fd` |
  | mcpelauncher-updates | pull request 4 | `145560d` |
  | mcpelauncher-core | `master` | `4fc11a6b` |
  | libc-shim | `master` | `72cb73d0` |
  | mcpelauncher-client | `master` | `c96e2b86` |

- **Look at the three `master` heads too.** The manifest can lag behind them: the fixes that got 1.26.71.1 past its
  first stop were there with no newer manifest commit.
- Upstream's mod `v27.0.22` has the same source as its `v26.30.0`, so the tag alone says nothing about 1.27.
- **Something new:** read those commits first. They may hold the fix for what step 4 or 7 finds. Take them the way
  [ADR-017](../decisions/ADR-017-upstream-before-1-27.md) did, one commit each with a row in [patches.md](patches.md).
  Never use upstream's built mod (ADR-010 option B).
- From: ADR-017, [compat-mod.md](compat-mod.md) "Branches and tags",
  [latest-release.md](latest-release.md) "Builds tried".

## 3. Set up a work folder

Nothing from here on touches the real data folder except to copy from it. Put in the new version's name and code.

```sh
mkdir ~/bmac-new && cat > ~/bmac-new/env.sh <<'END'
VERSION=1.27.0.1
CODE=972700001
WORK="$HOME/bmac-new"

OLD="$WORK/data/versions/1.26.71.1"
NEW="$WORK/data/versions/$VERSION"
FILES="$WORK/data/launch-files"
ENGINE="$WORK/core/$(sed -n 's/^commit=//p' core.lock)/src"

in_work() {
  set -- env BMAC_DATA_DIR="$WORK/data" BMAC_CORE_CACHE="$WORK/core" "$@"
  [ ! -f "$WORK/hashes" ] || set -- env BMAC_LAUNCH_HASHES="$WORK/hashes" "$@"
  "$@"
}
trybmac() { in_work just bmac "$@"; }
trysmoke() { in_work env BMAC_SMOKE_PROFILE="$1" scripts/smoke-launch.sh; }
last_log() { ls -t "$WORK/data/logs/$1"/*.log | head -1; }

exports() { xcrun nm -D --defined-only --just-symbol-name "$1" | sed 's/@.*//' | sort -u; }
signatures() { strings -a "$1" | grep -xE '\(([ZBCSIJFD[]|L[A-Za-z0-9_/$]+;)*\)\[*([VZBCSIJFD]|L[A-Za-z0-9_/$]+;)'; }
gl_names() { strings -a "$1" | grep -xE 'gl[A-Z][A-Za-z0-9]+'; }
each() { for lib in "$2"/lib/arm64-v8a/*.so; do "$1" "$lib" | sed "s|^|$(basename "$lib") |"; done | sort -u; }
names() { cut -d' ' -f2 "$1" | sort -u; }
END
```

Then copy the files and build the engine:

```sh
. ~/bmac-new/env.sh
REAL="$HOME/Library/Application Support/bmac"
mkdir "$WORK/data" && mkdir "$WORK/data/versions" "$WORK/out" &&
  cp -cR "$REAL/versions/$VERSION" "$REAL/versions/1.26.71.1" "$WORK/data/versions/" &&
  cp -cR "$REAL/launch-files" "$WORK/data/"
in_work scripts/fetch-core.sh
ls "$ENGINE"
```

- **Good:** no error, and the last command lists `mcpelauncher-core`. The engine build takes a few minutes. It is
  separate from the shared one because step 9 rebuilds it, and because a launch from another data folder repoints a link
  in the shared one.
- **To go on later**, in a new shell or on another day: skip this step and start with the first line of the block you
  need. After an engine fix with a new pin in `core.lock`, run `in_work scripts/fetch-core.sh` again.
- **If the engine build stops**, for example on a failed download, run `in_work scripts/fetch-core.sh` again. **If the
  copy stops**, start clean.
- Keep the folder out of `/tmp`: macOS removes files there that nothing has used for three days, and step 4 does not
  notice a missing asset.
- **To start clean:** `mv ~/bmac-new ~/"bmac-old-$(date +%s)"`, then run this step. Both blocks
  refuse a folder that is already there (`File exists`), so a second run cannot put the released mod back over the test
  one.
- Another work folder's path has to be short, as a launch refuses a data folder path of more than 63 bytes, and has to
  replace `~/bmac-new` in every block.
- From: [the launch files page](../manual/M1-launch-files.md), [core-build.md](core-build.md) "Install layout".

## 4. Check the files

```sh
. ~/bmac-new/env.sh
in_work scripts/check-release.sh "$NEW" "$FILES"
```

It takes about ten seconds, changes neither folder, and prints one line for each check from 4a to 4e: `OK`, `MISSING`
with the names, or `NOT CHECKED` with the reason. 4f is a comparison to run by hand. Each run leaves its lists of names,
about 40 MB, in a new folder under `$TMPDIR` and prints the path. Delete it when you no longer need the lists.

- **Good:** `PASS check-release`. 1.26.71.1 gives:

  ```
  OK protected libraries: every library declares its imports
  OK PlayFab: all 26 names the game takes from it
  OK PlayFab exports: all 98 names the game's own copy exports
  OK libmaesdk: all 26 names the game takes from it
  OK names the engine replaces or calls: the game has all 75
  OK system functions: the engine has all 566
  OK libraries the game loads: the version, bmac or the engine has all 15
  PASS check-release: nothing in 1.26.71.1 is missing, by its files
  ```

- **Exit code:** 0 only for that. 1 when a name is missing, 2 when a check could not run: an unreadable library, a
  missing tool, no engine source, or no room for the lists. Code 2 says nothing about the release. Fix the
  cause and run it again.
- **If it stops at a healthy library** with "its relocations are in a form this script does not read" or "it has 0 of
  its section for a table", the release packs its libraries in a new way. Extend the reader in the script; the release
  itself may be fine.
- **The engine it reads** is the commit in `core.lock`, from the work folder because of `in_work`. It refuses a source
  with changes in it, so after an engine fix, commit it, pin it and run `in_work scripts/fetch-core.sh` first.
- **`PASS` is about names.** That the engine names a function does not prove that it works; steps 7 and 8 do.

### 4a. Protected libraries

Google Play's PairIP protection fills in some imports of the libraries it wraps, and the engine cannot load a library
that leaves any for it. The line names each such library with the number it leaves, as in `libmaesdk.so(189)`. The
game's own `libPlayFabMultiplayer.so` and `libmaesdk.so`, which bmac replaces, and `libMallocRedirect.so`, which the
engine replaces, are not counted: the game never loads them.

- **If it names the substitute `libmaesdk.so`:** take another one, as in 4c.
- **Blocker:** any other library. bmac has no replacement for it, and filling the imports in itself is ruled out. Stop
  and take it to Nasir.
- From: [ADR-012](../decisions/ADR-012-own-protected-libraries.md) "What to recheck per release" and option C.

### 4b. PlayFab

Two lines compare the game's own `libPlayFabMultiplayer.so` with bmac's copy, Microsoft's PlayFab 1.9.5. `PlayFab` is
about the names the game imports from it, `PlayFab exports` about every name the game's copy exports. The second is
needed because 1.9.0 has all the imported ones and still crashed 1.26.71.1 on its first HTTP call: it lacks the ten
`PFPubSub*` names, which the game does not import.

- **If either prints names:** 1.9.5 is too old, and the game would crash without a clear error. Find a newer release
  with `git ls-remote --tags https://github.com/PlayFab/PlayFabMultiplayer` (1.9.8 on 2026-12-23), put its
  `bin/arm64-v8a/libPlayFabMultiplayer.so` in place of the one in `$FILES`, and run the check again.
- From: [ADR-011](../decisions/ADR-011-latest-release-run.md) "What works",
  [latest-release-run.md](latest-release-run.md).

### 4c. libmaesdk

What the game imports from its own `libmaesdk.so` and 1.26.0.2's copy, the substitute, does not export. The rest of the
exports is not compared: the substitute lacks thousands of the C++ names in 1.26.71.1's copy, and the game plays.

- **If it prints names:** the substitute is too old. The next candidate is the newest older version whose copy passes
  both this check and 4a. Only 1.26.0.2 is known to pass, and 1.26.33.1 and later are reported not to. Each candidate
  is a download of about 1 GB, by Nasir. Put its library in place of the one in `$FILES/substitutes`: the script
  refuses to choose between two.
- From: [ADR-013](../decisions/ADR-013-libmaesdk-substitute.md) decisions 1 and 2.

### 4d. Names the engine replaces or calls

The names the engine looks for in the game and does not find, or finds only in another library. The engine drops such a
hook without an error. `JNI_OnLoad` stands with its library, as in `JNI_OnLoad(libPlayFabMultiplayer.so)`: the engine
calls it in PlayFab, FMOD and the game's main library, and goes on without a word when it is not there.

- **If it prints names:** look for the new spelling, for example with
  `exports "$NEW/lib/arm64-v8a/libminecraftpe.so" | grep getifaddrs`, and add it in the engine beside the old one. Then
  add the old one to `not_expected` in the script, which lists the names the engine looks for that 1.26.71.1 plays
  without.
- The ones that stopped 1.26.71.1 were the `getifaddrs` pair, which moved from `rtc::` to `webrtc::`, and the
  `Java_com_xbox_httpclient_*` names. No world loads without the pair, or without those names in
  `libHttpClient.Android.so` or `libminecraftpe.so`. PlayFab's copies of them do not count.
- `Found hook:` lines in a game's log prove nothing: they appear for names the game does not have.
- From: ADR-013 "What breaks per release", [ADR-014](../decisions/ADR-014-local-world-join.md) "The cause".

### 4e. System functions and libraries

The functions the game, or a library bmac puts in, takes from Android and the engine does not provide, and the libraries
they load that nobody has. Names that the engine's source holds only in a comment or for Linux count as missing.

- **If it prints a function,** first see whether it is Android's at all: a name also appears here when one of the
  game's own libraries stopped exporting it. `each exports "$OLD" | grep -w NAME` shows which library had it. A game
  library that the engine replaces, such as `libMallocRedirect.so`, does not count as having it.
- **If it is Android's,** the game stops at start with `cannot locate symbol`, as 1.26.71.1 did on `pthread_sigmask`.
  Look in upstream's libc-shim first (step 2).
- **If it prints a library:** when `$OLD` has it, the download may be incomplete. Otherwise it is one of Android's that
  the engine lacks.
- From: [latest-release.md](latest-release.md) "Builds tried", ADR-010 "Consequences".

### 4f. Java calls and GL functions

```sh
. ~/bmac-new/env.sh
for kind in signatures gl_names; do
  each $kind "$OLD" > "$WORK/out/old.$kind"
  each $kind "$NEW" > "$WORK/out/new.$kind"
done
wc -l "$WORK"/out/old.* "$WORK"/out/new.*
comm -13 "$WORK/out/old.signatures" "$WORK/out/new.signatures"
comm -13 <(names "$WORK/out/old.gl_names") <(names "$WORK/out/new.gl_names")
```

- **Good:** no count is 0, and nothing after them. 1.26.71.1 has 339 signatures and 207 GL names. After a
  `command not found` or another error, an empty answer means nothing.
- **A new Java signature** is a hint, not a blocker. Expect `(JJ)V` or similar in `libHttpClient.Android.so`: the 1.27
  betas call `doRequestAsync` with a second number, and the engine already has that form. A new method that uses an old
  signature does not show here. Step 9 finds those.
- **A new GL name** needs its arguments counted by hand in the Khronos headers; there is no command for it. More than
  eight integer or pointer arguments, with the ninth or a later one 32-bit, can mean a wrapper in the engine. The page
  has the rule.
- From: ADR-013, ADR-017, [gl-stack-arguments.md](gl-stack-arguments.md) "For another game version".

## 5. Move the mod's version bound

The compatibility mod loads PlayFab only for version codes below its bound, which stops at 1.26.71.1. Without PlayFab
the game hangs at start. Move the bound only when 4b and 4c pass. This build is for testing and is not published.

```sh
. ~/bmac-new/env.sh
[ -d "$WORK/mod" ] || git clone -b bmac https://github.com/Riftal-Games/mcpelauncher-updates "$WORK/mod"
sed -i '' "s/2113000, 2607102/2113000, $((CODE - 970000000 + 1))/" "$WORK/mod/src/main.cpp"
git -C "$WORK/mod" diff
(cd "$WORK/mod" && ANDROID_NDK_ROOT="$HOME/Library/Android/sdk/ndk/27.1.12297006" scripts/build-bmac.sh) &&
  cp "$WORK/mod/out/bmac/libmcpelauncher-updates.so" "$FILES/mods/" &&
  (cd "$WORK/data" && shasum -a 256 launch-files/mods/*.so launch-files/mods/patches/*.so) > "$WORK/hashes"
```

- **Good:** the diff changes one line to the number `echo $((CODE - 970000000 + 1))` prints, and the build prints a size
  and a sha256. After a corrected `CODE`, run `git -C "$WORK/mod" restore src/main.cpp` before the block, or the first
  number stays. The new bound is one above the version
  code without its leading `970000000`, as the bound itself is excluded. Leave the second check, `2601000, 2604999`, as
  it is.
- `trybmac` and `trysmoke` give the `hashes` file to bmac as `BMAC_LAUNCH_HASHES`, which lets a debug build accept these
  files in place of the released ones.
- The block can be run again. After a change to PlayFab's file (4b) it has to be, for its hash.
- **If the bound has moved since:** when `git diff` prints nothing, 1.26.71.1 is no longer the newest version the mod
  covers. Put the current number in the `sed` line.
- From: [compat-mod.md](compat-mod.md) "bmac's commits", "Build" and "Per release".

## 6. Add the recipe

There is no command: edit `builtin()` in `crates/launcher-core/src/launch/recipe.rs` on a task branch. In the
app, a version is listed, downloaded and started only when it has an entry there, under its exact name. The command line
downloads any version but starts only those. If step 4 found nothing, the entry
is 1.26.71.1's with another `version`.

- **Files under `mods/` and `mvk-angle/` are shared.** Two recipes that expect different builds of one file make the
  fetch refuse. So when the mod or PlayFab changes, 1.26.71.1's recipe changes with it, or goes.
- **Only a changed PlayFab, mod or graphics set** also needs its URL, size and sha256 in `builtin()` in
  `crates/launcher-core/src/launch_files/mod.rs`.
- **Three tests in launcher-core fail** as soon as there is a second recipe, because each holds bmac to one:
  `the_built_in_recipe_checks_the_documented_files`, `there_is_one_recipe` and
  `the_built_in_recipe_takes_libmaesdk_from_1_26_0_2s_version_code`. The second guards `LaunchFiles::for_version`, which
  hands out every recipe's files. That is right only while the recipes need the same ones; otherwise make it choose by
  version.
- `NEWEST` in `crates/launcher-core/examples/mock_google.rs` is the version the E2E tests download.

```sh
. ~/bmac-new/env.sh
trybmac profiles list
trybmac launch p1 --check
```

- **Good:** a line with `p1`, `Default` and the new version, then `ready`. bmac makes the profile `p1` when it first
  reads a data folder without profiles, and gives it the newest version there.
- `bmac has no launch recipe for 1.27.0.1`: the name in the recipe is not the exact one.
- `a launch file is not the expected build`: `$WORK/hashes` is missing or older than the files. Run step 5 again.
- From: ADR-015, T-073, `recipe.rs`.

## 7. First launch

```sh
. ~/bmac-new/env.sh
trysmoke p1
LOG="$(last_log p1)"
grep -E 'Game version:|Loaded [0-9]+ mods|Failed to load Minecraft:|Loaded Minecraft library$' "$LOG"
grep -E '\[GL\] Version|^Signal [0-9]+ received' "$LOG"
grep -c 'patches/libPlayFabMultiplayer.so' "$LOG"
```

- **Good:** `PASS smoke-launch`. The log has the new game version, `Loaded 1 mods`, `Loaded Minecraft library`, `OpenGL
  ES 3.1` and no `Signal` line, and the count is not 0. One `Failed to load Minecraft:` line about `glBindRenderbuffer`
  comes first in every healthy run.

**The start-up fault.** The game faults once at start, and the engine repairs that and goes on, but only when the
fault arrives as signal 11, SIGSEGV (since engine `04160fe`, T-129). The engine logs nothing when it repairs, so a
start without a `Signal` line is the good answer. Otherwise the number in the first `Signal` line says where to look:

| The log | What it means |
|---|---|
| `Signal 10 received`, or another number than 11 | The fault changed its signal, so the repair did not run. Widen the condition in mcpelauncher-core's `crash_handler.cpp` |
| `Signal 11 received` before the game renders | The repair ran and did not know the instructions, or this is another crash. Compare the instructions at the fault with the pattern in `handle_fault` |
| No `Signal` line, no `Loaded Minecraft library`, 100% CPU | A protected library was loaded, or the repair repeats. Check the mod's bound (step 5) and 4a |
| `cannot locate symbol` about anything but `glBindRenderbuffer` | A missing system function. See 4e |

From: ADR-017 "Consequences", ADR-010 "Consequences", [ADR-019](../decisions/ADR-019-crash-causes.md) "What a crash
looks like to bmac".

## 8. Load a world

The start screen proves little: 1.26.71.1 reached it long before it loaded a world.

```sh
. ~/bmac-new/env.sh
trybmac launch p1
```

Press "Play Minecraft", or create a world, and walk around. Quit with Cmd+Q, start again and open the same world. Then:

```sh
. ~/bmac-new/env.sh
LOG="$(last_log p1)"
grep -cE "Opening level '" "$LOG"
grep -c 'Player Spawned: ' "$LOG"
trybmac content worlds p1
```

- **Good:** both counts are at least 1, the second run shows what the first one built, and the world is listed.
  1.26.71.1 took about 30 seconds from the button to the world. No sign-in is needed.
- **"Something went wrong" and no world listed:** the save failed. Last time the cause was a missing Java method
  (step 9).
- **"Connection timed out" after 90 seconds:** no HTTP answer reaches the game, or a sign-in inside it never ends. Check
  the `Java_com_xbox_httpclient_*` names (4d), then ADR-014 "How that becomes a timeout".
- Playing with others needs an Xbox sign-in, which only Nasir does.
- From: ADR-014, ADR-013 "Context", [local-world-join.md](local-world-join.md).

## 9. Java methods the engine lacks

When the game calls a Java method the engine does not have, it gets 0 or nothing and no error is logged. Only a build
that traces these calls shows them. Rebuild the work folder's engine with the trace, then play the same few minutes on
each version: start, create a world, open the inventory and the chat, quit.

```sh
. ~/bmac-new/env.sh
BUILD="$(dirname "$ENGINE")/build"
cmake -DJNIVM_ENABLE_TRACE=ON "$BUILD"
ninja -C "$BUILD" mcpelauncher-client

missing() { grep -ohE '(Unresolved symbol|Call Unknown [A-Za-z ]*Function),? Class=.*' "$1" | sort -u; }
trybmac profiles list | grep -q '^p2' || trybmac profiles create old --version 1.26.71.1
trybmac launch p1
trybmac launch p2
missing "$(last_log p1)" > "$WORK/out/new.missing"
missing "$(last_log p2)" > "$WORK/out/old.missing"
comm -13 "$WORK/out/old.missing" "$WORK/out/new.missing"
```

- **Good:** nothing. 1.26.71.1 already has some missing methods that do no harm, which is why the two are compared.
- **If it prints lines:** each names a class, a method and its signature. Those of `MainActivity` that return a number
  come first: a missing `getTotalSpace` told the game that the disk had 0 bytes, so no world was saved. Add the method
  in mcpelauncher-client's `src/jni/`.
- Build the engine without the trace again before step 11: `cmake -DJNIVM_ENABLE_TRACE=OFF "$BUILD"`, then `ninja` as
  above.
- From: ADR-013 "What breaks per release", [libmaesdk-substitute.md](libmaesdk-substitute.md) "Gap 1".

## 10. Lines that name damaged game files

bmac may tell a player that game files are damaged only from log lines that belong to one game version (ADR-019, proofs
A and B). Make both kinds of damage on the copy, and see whether the lines are the same.

```sh
. ~/bmac-new/env.sh
proof() {
  grep -E 'Failed to load Minecraft: |Unable to locate asset: |Loaded Minecraft library$|abi: terminating|^Signal ' \
    "$(last_log p1)"
}

mv "$NEW/lib/arm64-v8a/libpairipcore.so" "$WORK/out/"
trybmac launch p1
proof
mv "$WORK/out/libpairipcore.so" "$NEW/lib/arm64-v8a/"

mv "$NEW/assets/assets/bootstrap.json" "$WORK/out/"
trybmac launch p1
proof
grep -A 1 'Unable to locate asset: ' "$(last_log p1)"
mv "$WORK/out/bootstrap.json" "$NEW/assets/assets/"
```

- **Good for A**, the library: no `Loaded Minecraft library`, at least two `Failed to load Minecraft: dlopen failed:`
  lines, the last one starting `library "libpairipcore.so" not found`, then `Signal 11 received`.
- **Good for B**, the asset: `Loaded Minecraft library`, then `Unable to locate asset: bootstrap.json`, then a line that
  is only `libc++abi: terminating`, then `Signal 11 received`. The last `grep` must show `terminating` directly after
  the asset line, with nothing between them.
- **If you stop halfway,** move the file back from `$WORK/out` before anything else: `--check` says `ready` without it.
- In both, `bmac launch` reports a crash with exit code 11.
- **If not:** nothing breaks for the player, who sees "The game closed unexpectedly" as for any crash. Record the new
  lines in ADR-019, and change T-143's patterns if it is built. This step never holds up a release.
- From: [ADR-019](../decisions/ADR-019-crash-causes.md) "The cause" and "Excerpts".

## 11. Release it

Items 1 to 3 are done by hand; there is no command for them beyond the ones they name.

1. **The engine**, if it changed: one commit per concern on the submodule's `bmac` branch, a row in
   [patches.md](patches.md), the new pin in bmac-core and in `core.lock`, then `just core`. Pushing is public: Nasir's
   go-ahead.
2. **The mod:** commit the new bound on the `bmac` branch, with the comment above it. Tag that commit `bmac-2`,
   signed, run `scripts/build-bmac.sh` from it, and make a release with the five files of `out/bmac/`. A release is
   never rebuilt in place. Publishing is public: Nasir's go-ahead. Record it in [compat-mod.md](compat-mod.md).
3. **The recipe:** the released mod's sha256 and size in `recipe.rs`, and its URL, size, sha256 and archive name in
   `launch_files/mod.rs`. Update the file table and the hash list in [the launch files
   page](../manual/M1-launch-files.md).
4. **The released files, not the test ones.** `mvk-angle`, PlayFab and the substitute are fetched again only if they
   changed. The substitute needs Nasir's Google account.

   ```sh
   . ~/bmac-new/env.sh
   mv "$WORK/hashes" "$WORK/out/"
   trybmac launch-files fetch
   trybmac launch p1 --check
   trysmoke p1
   trysmoke p2
   trybmac versions remote
   ```

   **Good:** `ready` twice, `PASS smoke-launch` for the new version and for 1.26.71.1 (`p2`, made in step 9), and the
   new version listed as `in-range`. If the engine changed after step 8, load a world once more. Then run
   `scripts/gate.sh full`: `GATE full PASS`.
5. **Nasir** opens the app on the real data folder, picks the new version, and plays. After step 1 the version itself is
   on the Mac, but the new mod is not. By the app's code (`headerAction.ts`) the button then says Download, fetches only
   the launch files that changed, and turns into Play. This has not been tried with a second version.

From: ADR-015 decisions 2 and 5, compat-mod.md "Release `bmac-1`".

## What was run for this page

On 2026-12-23, on copies of 1.26.71.1 and its launch files, steps 3, 4 and 9 with the engine at `04160fe`. No 1.27
file existed to try.

| Step | Run | Not run |
|---|---|---|
| 1 | `versions remote --all` | `check` and `download`: they need Nasir's account. Last run in S-10 |
| 2 | All | |
| 3 | All, from a test folder in place of the real data folder, with the engine's source copied from the shared cache first. Also a second run, a clean start, and `trybmac` and `trysmoke` in a shell without `env.sh` | |
| 4 | All, with 1.26.71.1 as both the old and the new version. The script was also run on 2026-12-24 on copies with one fault each: a swapped library, a changed name, imports left open, a missing or damaged file, no engine source, no room for the lists. It reported each one | Two different versions |
| 5 | All, with the code of 1.27.0.22. Without the `sed` line the build gives `bmac-1`'s sha256 | The game with that mod |
| 6 | All, with 1.26.71.1's files under another version's name | |
| 7, 8 | The `grep` lines, on the log of an earlier 1.26.71.1 run, and `content worlds` | The launches. The smoke launch and a world last passed on 1.26.71.1 in T-129 |
| 9 | The build, and `missing` on lines made up from the engine's source | The launches, so what 1.26.71.1 misses is not listed |
| 10 | `proof` on ADR-019's excerpts, and that `--check` says `ready` with either file gone | The launches. Last run in S-19 |
| 11 | `versions remote` and `--check`, as part of steps 1 and 6 | Everything else |
