# ADR-019: Which crash causes bmac can name

Status: proposed
Date: 2026-12-23
Spike: S-19 (docs/tasks/S-19-crash-causes.md)

## Context

After a crash the profile header says "The game closed unexpectedly", whatever happened. T-143 to T-145 want a line
that says what to do instead. This records which causes the game's exit and log prove, and which they only suggest.

Everything marked "provoked" was run on 1.26.71.1 with bmac-core `0f6d546` through a debug `bmac launch`, in a test
data folder with copies of the game, the launch files and the engine, a new profile and a flat world made for the
test. A file "removed after the check" was moved away while `bmac launch` waited for the running game's lock, which
it takes between its check and the start. The world was opened with `minecraft://connect/?localLevelId=<folder>`, sent
to the running client. `<data>` stands for the data folder, `<lib>` for `<data>/versions/1.26.71.1/lib/arm64-v8a`.

### What a crash looks like to bmac

- The client catches SIGSEGV, SIGABRT, SIGFPE, SIGBUS and SIGILL, prints `Signal <n> received`, a backtrace and
  `program failed with unix signal number: <n>`, and exits with code `<n>` (`CrashHandler::handleSignal`,
  mcpelauncher-core `src/crash_handler.cpp`). bmac sees `Crash::Code(<n>)`.
- `Crash::Signal` means the handler did not finish. After SIGKILL the log just stops. It can also follow crash text:
  one run ended by signal 11 with `Signal 11 received` and part of the dump in the log. From source, not provoked: a
  stack overflow, as the handler has no stack of its own.
- **The number does not say what failed.** An exception in the client ends with 6. When the game's own code calls
  `std::terminate`, `libc++abi: terminating` is printed with no reason, then the abort-message call
  (`shim::android_set_abort_message`, libc-shim `src/common.cpp`) faults and the exit code is **11**, the same as a
  bad pointer. The older runs in device-support.md had 6 after that line.
- **Exit code 51 is not reached when a library is missing.** After two failed loads the client unloads `libfmod.so`
  and tries again, and the third try uses the unloaded handle and faults (`MinecraftUtils::loadMinecraftLib`,
  mcpelauncher-core `src/minecraft_utils.cpp:635`, into `linker::get_library_base`). The exit code is 11. With
  `MCPELAUNCHER_PATCH_FMOD=0`, which skips that handle, the same missing file gives 51.

### Runs

| What was done | Exit | What the log shows | Named as |
|---|---|---|---|
| Nothing (25 s, then stopped) | 0 | One `Failed to load Minecraft:` line, then `Loaded Minecraft library` | - |
| `kill -SEGV`, 4 s after loading | 11 | `Signal 11 received` after `Loaded Minecraft library` | general |
| `kill -ABRT` | 6 | `Signal 6 received`, no `terminating` line | general |
| `kill -9` | signal 9 | Stops mid-run, no crash text | general |
| Launch file removed: `libEGL.dylib` or `MoltenVK_icd.json` | 6 | `terminating ... EGL: Library not found` | general |
| Launch file removed: `libMoltenVK.dylib` | 6 | `terminating ... EGL: Failed to initialize EGL` | general |
| Launch file removed: `libGLESv2.dylib`, the compatibility mod or its PlayFab library | none | Hangs before `Loaded Minecraft library` until stopped (28 to 35 s watched) | not a crash |
| Launch file removed: `libmaesdk.so` | 11 | Two `library "libmaesdk.so" not found` lines | general |
| Game file removed or cut short: `libpairipcore.so` (both), `libminecraftpe.so` (cut short) | 11 | Two `Failed to load Minecraft:` lines naming the file | `game_files` |
| Substitute `libmaesdk.so` cut short after the check | 11 | Two lines with the third shape below, naming the file under `launch-files/substitutes/` | general |
| Game file removed: `libminecraftpe.so` | 11 | Two `library "libminecraftpe.so" not found` lines | general |
| Game file removed: `bootstrap.json`, or every asset | 11 | `Unable to locate asset: bootstrap.json`, `terminating` | `game_files` |
| Game file removed: `uniforms.json` | 11 | `Signal 11 received`, nothing about the file | general |
| Asset folders removed: `renderer`, `resource_packs`, `definitions`, `gui`, `icu` (one per run) | 0 | Runs (12 s, no world opened) | - |
| New profile's folder read-only | 6 | `terminating ... mkdir failed, path = ` | general |
| Used profile's folder read-only; world made read-only or deleted in play | 0 | Runs on (15 to 30 s) | - |
| `logs` folder read-only, or the disk full before the launch | not started | `bmac: could not write ...`, no game log | not a crash |
| Disk filled in play | 0 | Runs on for 25 s; the log cannot grow, so it has no later lines | - |
| World: chunk values damaged (3 of 3 runs) | 11 | `Opening level`, then `Signal 11 received` 4 to 5 s later | general |
| World: `level.dat` damaged or empty | 0 | No `Opening level` line | - |
| World: `CURRENT` removed; or the manifest, the database log or its table file damaged | 0 | Opens; the manifest is repaired | - |
| World: every value except the chunks damaged, or every value damaged | 0 | `Opening level`, then nothing more; 75 s in the longest run | - |
| `kill -SEGV` while a good world opens | 11 | The same lines as the damaged chunks | general |
| Window closed about 3 s into opening the world with damaged chunks | signal 11 | `Opening level`, `Window close: asking the game to quit`, then `Signal 11 received` | general |
| Window closed about 1 s into the same opening, and 1 s and 4 s into a good world's | 0 | Quits, once only by the client's 10 s limit | - |

## Decision

### The cause

One name, plus `unknown`.

| Name | Exit seen | Line for the player |
|---|---|---|
| `game_files` | 11 | Game files are missing or damaged, so delete this version in Settings and download it again. |
| `unknown` | any | The game closed unexpectedly |

`game_files` needs all of this:

- The outcome is `Crashed(Crash::Code(n))`, and the **first** line that is exactly `Signal <number> received` has that
  same number. A log cut before that line, a different number, or `Crash::Signal` gives `unknown`. The client prints
  its first signal and exits with it, so a mismatch means the log and the exit do not belong together.
- Before that `Signal` line, proof A or proof B.

These rules, run over the 60 logs of this spike, gave `game_files` for the 8 runs with a damaged version folder that
the table names so, and for no other.

Both proofs look for the line `^\d\d:\d\d:\d\d Info  \[Launcher\] Loaded Minecraft library$` (two spaces after `Info`).

**Proof A: a library did not load.** No `Loaded Minecraft library` line; at least two lines that start with the prefix
below; and the last of them is, as a whole line, the prefix and one of the three shapes.

```
prefix  ^\d\d:\d\d:\d\d Error \[MinecraftUtils\] Failed to load Minecraft: dlopen failed: 
1       library "NAME" not found(: needed by .+)?$
2       file offset for the library "NAME" >= file size: \d+ >= \d+$
3       "/.+/NAME" has invalid shdr offset/size: \d+/\d+$
```

`NAME` has no `/` and no `"`. In shape 3 the quoted path starts right after the prefix, and `NAME` is what follows its
last `/`; the end of the line fixes where the path stops, whatever characters the path holds. The path is never kept.

It is `unknown` after all when `NAME` is

- a library the launch took from another version (`substitutes` in the launch, filled from the recipe; today only
  `libmaesdk.so`), in any shape, or
- `libminecraftpe.so` in shape 1.

Both are repaired by the header's Download, not by deleting the version: see "Merged into the general line". A version
is only launched with a recipe tested on it, so any other library it asks for is in the version folder.

**Proof B: the start-up asset is missing.** `Loaded Minecraft library` was seen, and these two whole lines follow each
other directly:

```
^\d\d:\d\d:\d\d Error \[Minecraft\] Unable to locate asset: bootstrap\.json$
^libc\+\+abi: terminating$
```

`terminating due to ...` does not count: that is the client's own exception, printed by another runtime. Other lines
can sit between `terminating` and `Signal <n> received`, as other threads still write; one of the four runs had one
there. Only `bootstrap.json` was seen to give this pair, so no other asset name counts.

### Where each line comes from

Line numbers are those of the submodules at bmac-core `0f6d546`.

| Line | Printed by |
|---|---|
| `Loaded Minecraft library` | `main`, mcpelauncher-client `src/main.cpp:560` |
| `Failed to load Minecraft: ...` | `MinecraftUtils::loadMinecraftLib`, mcpelauncher-core `src/minecraft_utils.cpp:981`; the reasons are the linker's: `bionic/linker/linker.cpp:1421,1425` (shape 1), `linker.cpp:1252` (2), `linker_phdr.cpp:358` (3) |
| `mkdir failed, path = ` | Thrown by `FileUtil::mkdirRecursive`, file-util `src/FileUtil.cpp:50`, called from `main` (`main.cpp:311,365`) and `XboxLiveHelper` (`src/xbox_live_helper.cpp:102`); printed by macOS's C++ runtime |
| `EGL: ...` after `terminating` | Set by GLFW (`src/egl_context.c`), thrown by the `GLFWGameWindow` constructor, game-window `src/window_glfw.cpp:42`; printed by macOS's C++ runtime |
| `libc++abi: terminating` alone | The game's `libc++_shared.so`, on `std::terminate` |
| `Signal <n> received` | `CrashHandler::handleSignal`, mcpelauncher-core `src/crash_handler.cpp:17` |
| `Unable to locate asset: `, `Opening level '`, `Player Spawned: ` | The game's `libminecraftpe.so`, through its Android log. The functions were not looked for |

### Excerpts

`game_files`, A, a removed library. The first load always fails in a healthy run too, on a symbol. The cut-short
files gave the other two shapes:

```
21:09:28 Error [MinecraftUtils] Failed to load Minecraft: dlopen failed: library "libpairipcore.so" not found: needed by <lib>/libminecraftpe.so in namespace 
...
21:09:28 Error [MinecraftUtils] Failed to load Minecraft: dlopen failed: library "libpairipcore.so" not found: needed by <lib>/libminecraftpe.so in namespace 
Signal 11 received
```

```
21:11:49 Error [MinecraftUtils] Failed to load Minecraft: dlopen failed: file offset for the library "libpairipcore.so" >= file size: 0 >= 0
21:11:50 Error [MinecraftUtils] Failed to load Minecraft: dlopen failed: "<lib>/libminecraftpe.so" has invalid shdr offset/size: 340428840/1792
```

`game_files`, B:

```
21:27:27 Error [Minecraft] Unable to locate asset: bootstrap.json
libc++abi: terminating
Signal 11 received
```

`game_files`, B, with a line in between:

```
21:27:04 Error [Minecraft] Unable to locate asset: bootstrap.json
libc++abi: terminating
21:27:04 Trace [JniSupport] Invoking start activity callbacks
Signal 11 received
```

`unknown`, a cut-short substitute:

```
21:46:19 Error [MinecraftUtils] Failed to load Minecraft: dlopen failed: "<data>/launch-files/substitutes/1.26.0.2/libmaesdk.so" has invalid shdr offset/size: 6619648/1728
```

`unknown`, a new profile's folder that cannot be written:

```
libc++abi: terminating due to uncaught exception of type std::runtime_error: mkdir failed, path = <data>/profile-data/p2/proc/
Signal 6 received
```

`unknown`, a world with damaged chunks, then the same with the window closed while it opened:

```
21:20:13 Info  [Minecraft] NO LOG FILE! - Opening level '<data>/profile-data/p1/games/com.mojang/minecraftWorlds/<world>/db'
21:20:13 Info  [Minecraft] NO LOG FILE! - Pack Stack - None
...
Signal 11 received
```

```
21:44:18 Info  [Minecraft] NO LOG FILE! - Opening level '<data>/profile-data/p1/games/com.mojang/minecraftWorlds/<world>/db'
...
21:44:21 Info  [Launcher] Window close: asking the game to quit
...
Signal 11 received
```

`unknown`, a missing graphics file, then `kill -ABRT`:

```
libc++abi: terminating due to uncaught exception of type std::runtime_error: EGL: Library not found
Signal 6 received
```

```
Signal 6 received
Backtrace elements: 17
...
program failed with unix signal number: 6
```

### Merged into the general line

- **Missing launch files.** The app checks the game again after every game, and a missing launch file turns Play into
  Download by itself (T-089). A second line would only repeat the button. The same holds for a missing
  `libminecraftpe.so`: the version then counts as not installed. The graphics lines cannot be trusted to mean a file
  anyway: `Failed to initialize EGL` would also fit a Mac whose graphics did not start, where nothing is to be
  downloaded.
- **A folder the game cannot write** (`mkdir failed`). It proves that a folder could not be made, not why. The run that
  gave it was a read-only folder, where "check your free space" would be wrong. With a full disk bmac's own launch
  failed first and no game started. No one step fits both.
- **A crash while a world opens.** Damaged chunks crashed the game in all 3 runs, after `Opening level` and before
  `Player Spawned`, but the evidence is not good enough to tell the player anything:
  - `kill -SEGV` in a good world's opening leaves the same lines, so they give a place and not a cause.
  - Closing the window while the world opened, then the fault, leaves them too. The player ended that game.
  - Joining a server or a realm, leaving a world, and giving up on one that does not open were not checked. If one of
    them logs `Opening level` with no later spawn line, a later crash would be blamed on a world.
  - Both lines carried a `NO LOG FILE! - ` prefix in every run. Setting `content_log_file:1` in the game's options
    changed nothing and made no file, so their form with a content log file is unknown.

  To bring it back, check those cases by hand first.
- **`kill -9`, `kill -SEGV`, `kill -ABRT`, and every other crash.** The log proves no cause, and the player has no step
  to take.
- **A library that loads but lacks a symbol** (`cannot locate symbol`, twice). It means engine and game do not fit
  each other, which the player cannot repair. Not provoked.

### What wins

1. The outcome. `Quit`, `Stopped` and `Incompatible` never get a cause, whatever the log holds.
2. The exit against the first `Signal` line: no match, no cause.
3. `game_files`. Proofs A and B cannot both hold, as A needs `Loaded Minecraft library` absent and B needs it present.
4. `unknown` for everything else, and when the log is missing, empty or unreadable.

### Never guess from

- The exit code or signal number alone. 11 stood for a missing library, a missing asset, a damaged world and
  `kill -SEGV`.
- One `Failed to load Minecraft:` line, or the word `Error`. Every healthy run has the first
  (`cannot locate symbol "glBindRenderbuffer"`), and also `Failed to open database file: (14) unable to open database
  file`, `No database could be opened` and `Missing native symbol`.
- `terminating` alone, or its absence.
- The backtrace. A `kill -SEGV` prints whatever the main thread was doing, and the frames inside the game are
  addresses without names.
- A log that ends early. `kill -9` and a full disk both do that.
- Text found somewhere in a line. Paths and player names can hold anything, so every pattern is matched from the
  line's start to its end.

## Consequences

- Nearly every crash stays "The game closed unexpectedly", some damaged game files included (`uniforms.json`). T-143
  to T-145 now buy one line, for a version folder that lost or damaged a library or its start-up asset. Whether that
  is worth three tasks is Nasir's decision. Answer (Nasir, 2026-12-24): not for now. T-143 to T-145 are set aside.
- The line needs T-139 (Delete in Settings), so T-145 should land after it. bmac's own check looks only at the
  manifest and `libminecraftpe.so`: with another library gone it still answers `ready` and offers Play, never
  Download. A check before the launch could find such damage without a crash, but bmac keeps no list of the files a
  version should have: an install would first have to record each file's name and size.
- The matched text belongs to the engine and to one game version. A changed line falls back to `unknown`, not to a
  wrong cause. The steps for a new release (T-156) should repeat proofs A and B.
- Hangs are not crashes. A launch file removed after the check mostly gives a game that never loads, and the player
  has to press Stop.
- A player who closes the window can still get "The game closed unexpectedly", when the game faults on its way out.
- An engine fix would be worth a task: clear the `libfmod.so` handle before the third load, so that a game library
  that does not load exits with 51 again and reaches `Incompatible`. Proof A then no longer matches, as `Incompatible`
  gets no cause, so that task has to revisit this one.

Not checked:

- A `Signal` number that differs from the exit code, and a library that lacks a symbol. Both rules come from source.
- `mkdir failed` from a full disk.
- Other ways to damage a library. The linker has many more messages, such as `has bad ELF magic`; they give `unknown`.

## What T-143 builds

1. `CrashCause` in launcher-core's `launch`: `GameFiles` and `Unknown`, named `game_files` and `unknown`. It holds no
   path and no log text.
2. A function from an `Outcome`, the log's lines and the names of the launch's substitute libraries to a cause, by the
   proofs above. It reads the lines as they pass and keeps only: whether `Loaded Minecraft library` was seen, how many
   loads failed and whether the last failure counts, whether the line before was the missing asset, whether proof B's
   pair was seen, and the first `Signal` number. Nothing after that `Signal` line matters.
3. Tests that must give `game_files`: each of the three shapes, proof B, and proof B with a line between `terminating`
   and `Signal`.
4. Tests that must give `unknown`:
   - a healthy start (one failed load, then `Loaded Minecraft library`), then `Signal 11 received`;
   - two failed loads whose name is a substitute, once in shape 1 and once in shape 3, with the name given by the test
     and not fixed in the code;
   - two failed loads on `libminecraftpe.so` in shape 1, and on `cannot locate symbol`;
   - a shape's text later in a line, or with more text after it;
   - proof A or B with the log cut before the `Signal` line, exit code 11;
   - proof A or B with `Signal 6 received` and exit code 11, and with outcome `Crash::Signal(11)`;
   - an `Unable to locate asset: bootstrap.json` line with another line before `libc++abi: terminating`, the same pair
     with another asset's name, and the pair with `terminating due to ...`;
   - the `mkdir failed` line at its place, and `mkdir failed, path = ` inside another line;
   - the two `EGL:` lines, and both world excerpts;
   - an empty log.
5. Tests that proof A gives no cause at all with outcome `Quit`, `Stopped` or `Incompatible`.
6. `bmac launch` prints `bmac: crashed: <cause>`; the player's lines are the UI's (T-145).
