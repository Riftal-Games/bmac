# mcpelauncher-client: command line, environment and game folder

What `mcpelauncher-client` needs to start a game version on macOS arm64, read from upstream source on
2026-12-17 (spike S-2). Source wins where it and the docs disagree; the differences are listed at the end.
No game file, APK or Google Play request was used to write this page.

## Sources

All repos were shallow-cloned at the commits below. Every table row cites `[key] path:line`.

| Key | Repo | Commit | Why this commit |
|---|---|---|---|
| man | github.com/minecraft-linux/mcpelauncher-manifest | `fb58aa2dbd966573844fc3fe53dadcddb6719009` (2026-10-29) | Head of the default branch `ng`, same commit as tags `v1.8.7` and `v1.8.8` |
| cli | github.com/minecraft-linux/mcpelauncher-client | `78904982c13d7bcec7af4b572b18cac83d930d31` (2026-09-15) | Submodule pinned by `man`. The flags are the same on client `master` `61d957ec` (2026-12-09); only start-up internals differ |
| core | github.com/minecraft-linux/mcpelauncher-core | `8ada1e6c5dd182d2fafa598f964db7cdc4e18800` | Pinned by `man` |
| com | github.com/minecraft-linux/mcpelauncher-common | `d25a7e9e97a158c9bdec63947dd65b33d40dcedb` | Pinned by `man` |
| arg | github.com/minecraft-linux/arg-parser | `ba9f5e2e42fd2070fd7cfe7c10386ffdb544d208` | Pinned by `man` |
| fu | github.com/minecraft-linux/file-util | `47193f42d10f0bb4bfcab021f305acb6f76192a0` | Pinned by `man` |
| gw | github.com/minecraft-linux/game-window | `d073c2aace1521ae32d239ca4fc26b97e4b4a27e` | Pinned by `man` |
| lnk | github.com/minecraft-linux/mcpelauncher-linker | `1ac3ea6c1cf4f73a84d73f0bff510fba94a7d0f2` | Pinned by `man` |
| mbin | github.com/minecraft-linux/mcpelauncher-mac-bin | `24794e34aaf11130022e915d0986e6116877cac4` | Pinned by `man` |
| ui | github.com/minecraft-linux/mcpelauncher-ui-qt | `62fba0d760dcabcf8aa9b54e5539fc8d8fd140a9` (branch `ng`) | Pinned by ui-manifest `ng` `2e9fdafd374127385158d714e24f29da36cf276a`, which the macOS build uses ([mb] `.github/workflows/main.yml:18`) |
| mb | github.com/minecraft-linux/macos-builder | `3b132e6594adf3d21a48a04cda6ab214830fd992` (2026-09-19) | Default branch head |
| bmc | github.com/bedrock-mc/mcpelauncher-manifest | `ecc69c3c88b93b09d20ec03082eb16a8e19a8c5a` (2026-12-10) | Default branch head |
| bcli | github.com/bedrock-mc/mcpelauncher-client | `7834737b90756b57eec84914699f189322018c0b` | Pinned by `bmc` |
| bcore | github.com/minecraft-linux/mcpelauncher-core | `d806259909cd1f3d7aa739a73a4d8edb5de7b92e` | Pinned by `bmc` (upstream repo, newer commit than `core`) |
| bshim | github.com/bedrock-mc/libc-shim | `f7e7de47f24c6efd67a52f341119db0c6c94101c` | Pinned by `bmc` |
| bgw | github.com/bedrock-mc/game-window | `5e46f24546d917a285b834155cccc1e2a5e483d4` | Pinned by `bmc` |
| wiki | minecraft-linux.github.io (`/faq/`, `/troubleshooting/`, `/extra/extractor/`, `/source_build/launcher.html`) | accessed 2026-12-17 | Upstream docs |

`bmc` pins upstream `mcpelauncher-common` at `c5c88d91`; its `src/` and `include/` are identical to `com`
(checked with `diff -r`).

## Command-line grammar

- Arguments are space separated: `-dg <dir>`, not `-dg=<dir>`. The parser looks every token up in a
  table of exact names and prints `Unknown argument: <token>` and stops on anything else. [arg] `include/argparser/arg_parser.h:35-44`
- String and int flags take the next token as their value; a missing value is an error. [arg] `include/argparser/arg.h:32-38`, `include/argparser/arg_list.h:32-37`
- Bool flags take an optional value (`1/true/on/yes`, `0/false/off/no`, case-insensitive). Without a
  value, or when the next token starts with `-`, the flag means true. [arg] `include/argparser/arg.h:44-53`, `include/argparser/arg_list.h:39-44`
- `-m/--mods` may repeat; each value is also split on `,`. [arg] `include/argparser/arg.h:56-58`; [cli] `src/main.cpp:182-194`
- `-h/--help` prints the flag list and exits 1. [arg] `include/argparser/arg_parser.h:38-41`; [cli] `src/main.cpp:170-171`
- Special form: exactly one argument that does not start with `-` (`mcpelauncher-client <file-or-uri>`)
  does not start the game. It sends the file or `minecraft://` URI to an already running client over the
  socket `<default data dir>/file_handler` and exits. [cli] `src/main.cpp:124-139`, `src/main.cpp:55-68`

## Flags (upstream)

From [cli] `src/main.cpp:143-168` unless the row says otherwise.

| Flag | Short | Type | Default | Meaning | Source |
|---|---|---|---|---|---|
| `--help` | `-h` | – | – | Print help, exit 1 | [arg] `include/argparser/arg_parser.h:27,38-41` |
| `--version` | `-v` | bool | false | Print client and manifest commit, then open a 32x32 window and print GL vendor, renderer and version and the MSA daemon path; exit 0. Runs before the macOS ANGLE/MoltenVK set-up below, so its GL line does not show the MoltenVK path | [cli] `src/main.cpp:144,172-175,697-712` |
| `--game-dir` | `-dg` | string | primary data dir | Folder of one extracted game version (layout below) | [cli] `src/main.cpp:145,200-201`; [com] `include/mcpelauncher/path_helper.h:57-73` |
| `--data-dir` | `-dd` | string | `~/Library/Application Support/mcpelauncher/` | Data folder (worlds, options, settings, mods). Also narrows the launcher-file search, see "Launcher data files" | [cli] `src/main.cpp:146,202-203`; [com] `include/mcpelauncher/path_helper.h:45-49,75-79` |
| `--cache-dir` | `-dc` | string | `~/Library/Caches/mcpelauncher/` | Cache folder | [cli] `src/main.cpp:147,204-205`; [com] `include/mcpelauncher/path_helper.h:51-55,81-85` |
| `--import-file-path` | `-ifp` | string | empty | File to import into the game after start | [cli] `src/main.cpp:148,177` |
| `--uri` | `-u` | string | empty | `minecraft://` URI to send to the game | [cli] `src/main.cpp:149,178` |
| `--v8-flags` | `-v8f` | string | `--jitless` on macOS arm64, empty elsewhere | Passed to the game's V8 `SetFlagsFromString` | [cli] `src/main.cpp:150-157,554-562` |
| `--webrtc-debug` | `-drtc` | bool | false | WebRTC debug log to stderr | [cli] `src/main.cpp:158,564-573` |
| `--width` | `-ww` | int | 720 | Window width | [cli] `src/main.cpp:159,179` |
| `--height` | `-wh` | int | 480 | Window height | [cli] `src/main.cpp:160,180` |
| `--disable-fmod` | `-df` | bool | false | Do not load the host `libfmod.dylib` | [cli] `src/main.cpp:161,447-455` |
| `--force-opengles` | `-fes` | bool | `!GLCorePatch::mustUseDesktopGL()` | Create an OpenGL ES surface instead of the desktop-GL "glcorepatch" path | [cli] `src/main.cpp:162,181` |
| `--texture-patch` | `-tp` | bool | false | Texture rewrite for game 1.16.210 to 1.17.4x | [cli] `src/main.cpp:163,197` |
| `--stdin-import` | `-si` | bool | false | Read files to import from stdin | [cli] `src/main.cpp:164,182` |
| `--reset-settings` | `-gs` | bool | false | Write default client settings file, then continue | [cli] `src/main.cpp:165,286-293` |
| `--free-only` | `-f` | bool | false | Skip mods and exit 1 unless the game is a trial, Amazon or Education build. The upstream UI passes it when it has no verified Google Play licence | [cli] `src/main.cpp:166,496-500,591-594`; [ui] `gamelauncher.cpp:42-44` |
| `--emulate-touch` | `-et` | bool | false | Mouse acts as touch | [cli] `src/main.cpp:167,183` |
| `--mods` | `-m` | string list | empty | Extra mod folders, comma separated, repeatable | [cli] `src/main.cpp:168,184-194,498-500` |

### Extra flags in the bedrock-mc fork

The fork keeps every upstream flag and adds three. [bcli] `src/main.cpp:170-172,187-190`; [bmc] `README.md` ("bedrock-mc fork" section)

| Flag | Short | Type | Default | Meaning | Source |
|---|---|---|---|---|---|
| `--fps-cap` | `-fps` | int | 0 | Frame cap; 0 leaves only the unfocused cap (`unfocused_fps_cap` in the client settings file, default 15) | [bcli] `src/main.cpp:170`, `src/settings.cpp:62` |
| `--hidden` | `-hw` | bool | false | Keep the game window hidden | [bcli] `src/main.cpp:171` |
| `--agent-socket` | `-as` | string | empty | Unix socket for the agent control server (input, frame capture, state, quit) | [bcli] `src/main.cpp:172`; [bmc] `README.md` |

### Extra flags in bmac-core

Added by bmac-core's patches to the client ([patches.md](patches.md)); line numbers are in the patched
`mcpelauncher-client/src`.

| Flag | Short | Type | Default | Meaning | Source |
|---|---|---|---|---|---|
| `--window-title` | `-wt` | string | `Minecraft` | Title of the game window. One argument, so quote a title with spaces. For bmac to pass the profile's name (wired in the M1 launch task) | `main.cpp:161,182`, `fake_looper.cpp:85` |
| `--menubar` | `-mb` | bool | false | Show the engine's in-window menu strip ("File Mods View Video Help"). For developers. With the flag, `enable_menubar` in the client settings file still decides (default true); without it the strip is never drawn | `main.cpp:169,186`, `imgui_ui.cpp:617` |
| `--input-socket` | `-is` | string | none | Create a Unix socket at this path, through which another program of the same user presses keys and moves the mouse ("The input socket" below) | `main.cpp:174,182-189`, `fake_looper.cpp:129-139,217-220` |

Upstream draws the strip by default and has no flag for the title: it passes the fixed string `Minecraft` to
game-window's `createWindow` (`src/fake_looper.cpp:85` at client `61d957e`).

## Environment variables

Read at run time by the client or by libraries linked into it. "Presence" means any value turns it on.
Bool values use `true`, `1` or `on` ([cli] `src/util.cpp:7-14`; [core] `src/minecraft_utils.cpp:37-44`).

| Variable | Read by | Meaning | Default | Source |
|---|---|---|---|---|
| `HOME` | common | Home folder; falls back to `getpwuid` | – | [com] `src/path_helper.cpp:78-95` |
| `XDG_DATA_HOME` | common | Replaces the data home even on macOS (read after the Apple lookup), so the data dir becomes `$XDG_DATA_HOME/mcpelauncher/` | unset: `~/Library/Application Support` | [com] `src/path_helper.cpp:23-28`, `src/path_helper_osx.mm:4-16` |
| `XDG_DATA_DIRS` | common | Extra folders searched for launcher data files (`<dir>/mcpelauncher/<file>`) | unset: `/usr/local/share`, `/usr/share` | [com] `src/path_helper.cpp:31-47,139-143` |
| `XDG_CACHE_HOME` | common | Cache home; read after the Apple lookup, so it wins | unset: `~/Library/Caches` | [com] `src/path_helper.cpp:48-52`, `src/path_helper_osx.mm:29-37` |
| `PATH` | file-util | Search path for `msa-daemon` (Xbox sign-in) and `mcpelauncher-webview`, after the build-time `MSA_DAEMON_PATH` / `MCPELAUNCHER_WEBVIEW_PATH` relative to the binary | `/bin:/usr/bin` if empty | [fu] `src/EnvPathUtil.cpp:72-77`; [cli] `src/xbox_live_helper.cpp:19-22`, `src/xal_webview_qt.cpp:17-20` |
| `MCPELAUNCHER_CLIENT_RAW_INPUT` | client | Raw mouse input | false | [cli] `src/window_callbacks.cpp:22` |
| `MCPELAUNCHER_CLIENT_FORCED_INPUT_MODE` | client | Force input mode: 0 touch, 1 mouse, 2 gamepad, 3 auto | 3 | [cli] `src/window_callbacks.cpp:23`, `src/window_callbacks.h:63-72` |
| `MCPELAUNCHER_CLIENT_INPUT_SWITCH_DELAY` | client | Milliseconds before switching input mode | 100 | [cli] `src/window_callbacks.cpp:24,108`, `src/window_callbacks.h:73` |
| `AUDIO_SAMPLE_RATE` | client (SDL3 audio builds; `USE_SDL3_AUDIO` is ON by default) | Output sample rate | SDL default device rate | [cli] `src/fake_audio.cpp:144`; [man] `CMakeLists.txt:86` |
| `MCPELAUNCHER_PATCH_FMOD` | core | Hook the game's FMOD init (buffer and format below) | true | [core] `src/minecraft_utils.cpp:601` |
| `FMOD_DSP_BUFFER_LENGTH`, `FMOD_DSP_NUM_BUFFERS` | core | FMOD DSP buffer size and count | game's own values | [core] `src/fmod_utils.cpp:30-33` |
| `FMOD_SPEAKER_MODE` | core | FMOD speaker mode | 0 | [core] `src/fmod_utils.cpp:34` |
| `MCPELAUNCHER_DISABLE_TELEMETRY` | core | Stub the game's telemetry start | false | [core] `src/minecraft_utils.cpp:635-638` |
| `MCPELAUNCHER_LINKER_VERBOSITY` | linker | Android linker debug level (int) | 0 | [lnk] `src/linker.cpp:15-18` |
| `GAMEWINDOW_CENTER_CURSOR` | game-window | Presence: centre the cursor when it is captured. macOS builds use the GLFW backend by default | unset | [gw] `src/window_glfw.cpp:181`, `BuildSettings.cmake:1-4` |
| `GAMEWINDOW_SYSTEM_EGLUT` | game-window | Only in the Linux GLFW-with-EGLUT-fallback build; not in a default macOS build | false | [gw] `src/window_manager_glfw_fallback_eglut.cpp:15`, `CMakeLists.txt:19-24` |
| `ANGLE_DEFAULT_PLATFORM` | ANGLE (not in the repos read) | ANGLE backend. The client sets it to `vulkan` for game 1.26.10+ when `mvk-angle` is found (see below). The upstream UI sets `metal` or `gl` from the profile | unset | [cli] `src/main.cpp:251-259`; [ui] `gamelauncher.cpp:74-80` |
| `VK_ICD_FILENAMES` | Vulkan loader (not in the repos read) | The client sets it to the bundled `MoltenVK_icd.json` for game 1.26.10+ | unset | [cli] `src/main.cpp:254-259` |
| `LC_ALL` | – | Always overwritten with `C` by the client at start | – | [core] `src/minecraft_utils.cpp:33-35`; [cli] `src/main.cpp:141` |

### Extra environment variables in the bedrock-mc fork

| Variable | Meaning | Source |
|---|---|---|
| `MCPELAUNCHER_ANGLE_DIR` | Load `libEGL.dylib` from this folder instead of `mvk-angle`, for every game version. Without `MCPELAUNCHER_ANGLE_PLATFORM` it sets `ANGLE_DEFAULT_PLATFORM=metal` and does not set `VK_ICD_FILENAMES` | [bcli] `src/main.cpp:259-267` |
| `MCPELAUNCHER_ANGLE_PLATFORM` | ANGLE backend used with `MCPELAUNCHER_ANGLE_DIR` (default `metal`) | [bcli] `src/main.cpp:264-265` |
| `MCPELAUNCHER_NO_QUERY_BACKOFF` | Presence: turn off the GL query busy-wait workaround | [bcli] `src/fake_egl.cpp:269-272` |
| `MCPELAUNCHER_HTTP_NO_SHARE` | Presence: no shared curl handle | [bcli] `src/jni/lib_http_client.cpp:42` |
| `MCPELAUNCHER_HTTP_TIMING` | Presence: log HTTP timings | [bcli] `src/jni/lib_http_client.cpp:187` |
| `MCPELAUNCHER_CAPTURE_DEBUG` | Presence: log agent frame-capture steps | [bcli] `src/agent_server.cpp:449` |
| `MCPELAUNCHER_ALLOW_FORK` | Presence: allow `fork()` from game code on macOS (refused by default) | [bshim] `src/common.cpp:549-560` |

The fork reads every upstream variable above the same way ([bcli] `src/window_callbacks.cpp:25-27`,
`src/fake_audio.cpp:156`; [bcore] `src/minecraft_utils.cpp:629,670`, `src/fmod_utils.cpp:33-34`;
[bgw] `src/window_glfw.cpp:190`).

## Exit codes

| Code | When | Source |
|---|---|---|
| 0 | Game quit, SIGTERM included ("Signals" below); `-v`; file-send mode | [cli] `src/main.cpp:138,174,693` |
| 1 | Bad or unknown argument, `-h`, an `--input-socket` path that breaks a rule (bmac-core only), compat `libc.so`/`liblog.so` not found, game not found when no `-dg` is given, `--free-only` with a full game | [cli] `src/main.cpp:170-171,427-434,441-444,591-594` |
| 51 | `libminecraftpe.so` failed to load (missing, or unsupported version). The upstream UI maps 51 to "Incompatible Minecraft installation" | [cli] `src/main.cpp:538-541`; [ui] `gamelauncher.cpp:268` |

## Signals

Measured on 1.26.71.1 with bmac-core `a4498cf` (T-071, 2026-12-19); the window close with `e4ea80c` (T-072,
2026-12-19). Line numbers are in the patched `mcpelauncher-client/src`.

| Signal | What the client does | Source |
|---|---|---|
| SIGTERM | Asks the game to quit and exits 0. The handler only records the signal (`quit_signal.cpp:9-16`); the looper sees it the next time the game polls for events and calls `JniSupport::requestExitGame`, the call behind the game's own `ANativeActivity_finish` (`fake_looper.cpp:128-133`, `jni/jni_support.cpp:466-477`). That runs the activity's pause, stop and destroy callbacks, the game logs `Application shutdown successfully`, its main function returns and the client ends with `_Exit(0)` (`main.cpp:731-738`) | [patches.md](patches.md) `48b9d7d`, `ad61496`, `5ad2096` |
| Window close (not a signal): Cmd+Q, the close button, the menu's Quit, and File > Close in the in-window menu (`imgui_ui.cpp:651-652`, shown with `-mb`) | The same request as SIGTERM, made from the window's close callback: `WindowCallbacks::onClose` logs `Window close: asking the game to quit` and calls `JniSupport::requestExitGame` (`window_callbacks.cpp:84-98`). A thread started there ends the client with `_Exit(0)` 10 s later if it is still running | [patches.md](patches.md) `fc54b1d` |
| SIGINT | Not handled by the client. Read from source, not measured: once audio has started, SDL's handler takes it and nothing reads SDL's event queue, so it is dropped. `bmac launch` turns its own SIGINT into SIGTERM for the game (T-056) | SDL `src/events/SDL_quit.c` |

- **Timing.** From SIGTERM to `bmac launch` to the game process being gone: 0.7 s at the start screen and 0.7 s when
  sent 4 s after the start, while the game was still loading. bmac printed `bmac: stopping the game` and exited 0
  without using T-056's kill.
- **Why it was dropped before.** SDL is started for audio only (`jni/sdl3audio.cpp:7`, `fake_audio.cpp:20`). Starting it installs
  SDL's SIGINT and SIGTERM handlers wherever no handler is set; they queue a quit event that only SDL's event pump
  delivers, and the window is GLFW's, so nothing pumps it. The client sets its handler before SDL starts
  (`main.cpp:142`), and SDL leaves a handler that is already set alone.
- **A game that is not polling.** The request is acted on from the game's event poll. A game stuck outside it never
  sees the signal, and bmac's kill after the grace period (T-056) still applies.
- **Window close.** Upstream's `onClose` is `_Exit(0)` at once: exit status 0, but the activity's callbacks do not
  run, so the game is not told to save. In the fork, Cmd+Q sent to the game about a minute after `bmac launch`
  (no world entered) gave `Window close: asking the game to quit`, then `Application shutdown successfully`; the
  process was gone inside 2 s and `bmac launch` exited 0.
- **Which thread.** GLFW delivers the close callback from `pollEvents`, which the looper calls from the game's
  event poll (`fake_looper.cpp:171-173`), the same thread and call that act on SIGTERM. File > Close calls the
  callback from the menu's drawing code instead. `requestExitGame` takes a lock and starts the thread that runs
  the activity's callbacks, so either caller is safe and nothing of the game runs inside the window system's
  event dispatch.
- **The 10 s fallback.** It is not measured. It also ends a game whose save takes longer than 10 s; upstream gave
  such a save no time at all. SIGTERM has no fallback in the client: bmac's kill covers it.

## The input socket (`--input-socket`)

A bmac-core option ([patches.md](patches.md) `2d50bc6` to `b158fe1`; T-168). It is for a program that plays while the
game window is behind others. Without the option there is no socket, no thread and no other callback on the window.
With it there is still no thread: the client reads, answers and delivers where the game polls for events, right after
the window's own events (`fake_looper.cpp:213-221`). Read from source and covered by the client's unit test
(`ninja input-socket-test`, then `mcpelauncher-client/input-socket-test`); what the window does is read from
game-window's GLFW window, which a macOS build uses.

**The path.** Absolute, at most 103 bytes, not there yet (a dangling link counts as there), in a folder that belongs
to the user, that the group and others cannot write to, that is not itself a link, and whose access list lets nobody
in. Only that one folder is checked: choose a path whose folders are writable by the user alone all the way up, because
whoever can write to a folder further up can put another one in its place. An empty path or a second `--input-socket`
is refused too. A refusal is logged as
`Not starting the game, --input-socket cannot be used: <reason>` and ends the client with exit code 1 before the game
starts. `-v` and `-h` create no socket.

**The file.** Mode 0600 from the moment it exists. It goes on every ordinary exit: the game's quit, SIGTERM, the window
close with its 10 s fallback, and the client's own error exits. A crash, SIGKILL or an unhandled signal leaves it, and
the next launch with that path is refused until somebody deletes it.

**The connection.** One program at a time; another one is closed at once, and so is one of another user. When the
connection ends, every held key and button is released, the last one pressed first. If the program has only stopped
sending (`shutdown`), the lines already sent are still run and answered; if nobody reads the answers, the lines that
are left are dropped. A last line without its newline is dropped.

**Lines.** UTF-8, at most 1,024 bytes without the newline, one space between words, everything in lower case. Each line
gets one answer, in order: `ok`, or `err <reason>` for a line that changed nothing. A longer line gets one `err` and is
skipped to its end. Numbers are plain decimals such as `-12.5`. Control characters are refused, a carriage return
included.

| Line | What it does |
|---|---|
| `key down <name>`, `key up <name>` | Presses or lets go of a key. It stays down until `key up`. `err` if it is held already, or not held |
| `button down <left\|right\|middle> [<x> <y>]`, `button up <left\|right\|middle> [<x> <y>]` | The same for a mouse button. In a menu the pointer moves to the point first. Without a point it is where the last one was, and at first in the middle of the window |
| `move <x> <y>` | Moves the pointer, for menus. `err` while `look=1` |
| `turn <dx> <dy>` | Mouse motion, for mouse look, each value from -200 to 200. `err` while `look=0` |
| `scroll <dx> <dy>` | The mouse wheel, each value from -1 to 1: one line is at most one step, because the client cuts one event off there |
| `text <characters>` | Types into the text field that has the focus, everything after the first space. `err` while `text=0` |
| `state` | Answers `ok size=<w>x<h> look=<0\|1> text=<0\|1> held=<names>` |

Points are in the pixels of `size`, which are the window's own pixels (twice its points on a Retina screen), from the
top left: `x` from 0 to below the width, `y` from 0 to below the height, and an `err` for anything else. `look` is 1
when the game has taken the pointer for mouse look, `text` is 1 when a text field has the focus. `held` lists what this
program holds in the order it was pressed, separated by commas and empty for nothing; buttons are `button-left`,
`button-right` and `button-middle` there, because `left` is a key.

**Key names** (72):

- `a` to `z`, `0` to `9`, `f1` to `f12`
- `left`, `right`, `up`, `down`
- `space`, `enter`, `escape`, `tab`, `backspace`, `delete`
- `shift`, `ctrl`, `alt` (the left-hand keys)
- `comma`, `period`, `slash`, `backslash`, `semicolon`, `apostrophe`, `minus`, `equal`, `grave`, `left-bracket`,
  `right-bracket`

Good to know:

- **Command and the clipboard.** Command has no name, so the client's own copy and paste shortcuts are out of reach and
  the socket cannot read the clipboard. It can change it: a click on one of the game's copy buttons writes there
  (`jni/main_activity.cpp:192-194`).
- **F11** switches full screen, as it does on the keyboard. From behind other windows too: the game then covers the main
  screen.
- **Typing.** A key never types its character; `text` does. `backspace`, `delete` and `enter` do work in a text field:
  they send the same text first as the window does (game-window `src/window_glfw.cpp:390-400`).
  A held key does not repeat, so deleting three characters takes three presses.
- **Modifiers.** `shift`, `ctrl` and `alt` count for the keys this program presses, not for the person's, and the other
  way round. They are the left-hand keys. The person's right Shift, Ctrl or Alt is another key to the client, as on a
  keyboard where both are pressed: the game gets a press and a release of each, and if it takes the two for one, letting
  go of either may end the other's hold.
- **The same key held by the person too.** For the game it is down from the first press to the last release. Neither the
  person letting go nor the program letting go ends the other's hold.
- **Pace.** At most 8 lines are run each time the game polls, and a key or button changes at most once in that time, so
  a tap sent as two lines lasts at least until the next poll. The rest waits. A poll also reads at most 64 KiB
  and accepts at most 4 connections, so a program that sends or connects without end cannot stop the game. macOS may
  slow a window that is fully covered, and the socket with it.
- **Other devices.** After a touch or gamepad event the client ignores mouse and keyboard for a moment
  (`MCPELAUNCHER_CLIENT_INPUT_SWITCH_DELAY`), or for good with `MCPELAUNCHER_CLIENT_FORCED_INPUT_MODE`. A line in that
  time gets an `err`; a release that is due when the connection ends is tried again until it goes through.
- **The person's mouse over a window in the background** sends the game no motion. A wheel or a click there does reach
  the game, and a click brings the window forward. None of it ends what the program holds.
- **The person's pointer while `look=1`.** With the window behind, the game taking or giving back the pointer does not
  hide, hold or move it: GLFW applies that to the window with the keyboard focus only (`cocoa_window.m`,
  `_glfwSetCursorModeCocoa`). There is one exception. If the game took the pointer while its window was in front, a
  later move or resize of the window, F11 included, puts the pointer in the window's centre even from behind
  (`windowDidMove`, `windowDidResize`). When the window comes to the front it takes the pointer as usual.

**The log**, under `InputSocket`: the connection's start and end, each input when it is delivered, how long a key or
button was held at its release (`w up after 1500 ms`), and the reason for each refused line. Connections and refused
lines get at most 10 log lines a second each; the next message says how many were left out. What `text` types appears
only as its length, and a refused line is never quoted. `state` is not logged.

## The game folder (`-dg`)

This is one extracted game version. Upstream keeps them in `~/Library/Application Support/mcpelauncher/versions/<versionName>/`
([ui] `versionmanager.cpp:13`, `apkextractiontask.cpp:138`; [wiki] `/troubleshooting/`: `-dg ~/Library/Application\ Support/mcpelauncher/versions/1.2.3.4`).

### Which ABI on macOS arm64

`lib/arm64-v8a/`. The client picks the ABI folder at compile time from the host architecture
(`__aarch64__` gives `arm64-v8a`). [com] `src/path_helper.cpp:184-196`; [core] `src/minecraft_utils.cpp:968-970`.
The upstream UI starts a separate binary named `mcpelauncher-client-arm64-v8a` for that ABI on macOS:
upstream's macOS app is an x86_64 program running under Rosetta, and when it detects that it is translated it
starts the arm64 client ([ui] `supportedandroidabis.cpp:52-54`, inside `#if __APPLE__ && __x86_64__` and
`if(ProcessIsTranslated())`; [mb] `.github/workflows/main.yml:707`).

### Layout

The layout is what upstream extraction writes ([ext] `include/mcpelauncher/minecraft_extract_utils.h:19-39`, see ADR-002):

```text
<game dir>/
  AndroidManifest.xml        binary XML from the base APK
  lib/arm64-v8a/
    libminecraftpe.so        the game
    libc++_shared.so         and the other native libraries shipped in the APK
    ...
  assets/                    APK assets/ plus res/raw/, plus assets/icon.png
```

| Path | Need | What the client does with it | Source |
|---|---|---|---|
| `lib/arm64-v8a/libminecraftpe.so` | Required | Loaded as the game. With `-dg` the client does not check that it exists first; a missing file ends as exit 51, not as "Could not find the game" | [cli] `src/main.cpp:440-446`, [core] `src/minecraft_utils.cpp:935`; [com] `include/mcpelauncher/path_helper.h:63-67` |
| `lib/arm64-v8a/` (whole folder) | Required | Becomes the Android linker's `LD_LIBRARY_PATH`, so every other game `.so` is found here | [cli] `src/main.cpp:446` |
| `lib/arm64-v8a/libc++_shared.so` | Expected | Opened before the game; an error is logged if missing | [core] `src/minecraft_utils.cpp:554-557` |
| `lib/arm64-v8a/libfmod.so` | Optional | Opened for the FMOD hooks | [core] `src/minecraft_utils.cpp:599-602` |
| `lib/arm64-v8a/libpairipcore.so` | Optional | Opened if present ("Android Integrity Protection"); enables the sqlite shim below | [core] `src/minecraft_utils.cpp:617-624,639-640` |
| `AndroidManifest.xml` | Needed on macOS for game 1.26.10+ | Read for package and versionCode. Without it the version stays `0.0.0.0`, so the 1.26.10+ ANGLE/MoltenVK set-up is skipped | [cli] `src/main.cpp:231-246,251`; [core] `src/minecraft_version.cpp:11-28` |
| `assets/` | Required | Root of the fake Android `AssetManager`; also where relative file opens (`.`) are redirected | [cli] `src/jni/jni_support.cpp:247`, `src/main.cpp:387` |
| `assets/xboxservices.config` | Used by Xbox Live | Read by the Xbox Live JNI shim | [cli] `src/jni/xbox_live.cpp:14` |
| `assets/assets/fonts/Mojangles.ttf` or `assets/fonts/Mojangles.ttf` or `assets/fonts/SegoeWP.ttf` | Optional | Font for the in-game ImGui menu | [cli] `src/imgui_ui.cpp:177-183` |

The game's own file names beyond `libminecraftpe.so` vary by version; this spike did not open any game file.

### Launcher data files (not game files)

The client also loads files that ship with the launcher, not with the game. For macOS arm64 they come from
[mbin] `lib/`:

| File | Used for | Source |
|---|---|---|
| `lib/arm64-v8a/libc.so` | Variadic-call compat libc (arm64 macOS only); start fails with exit 1 if missing | [cli] `src/main.cpp:417-430`; [mbin] `lib/arm64-v8a/README.md` |
| `lib/arm64-v8a/liblog.so` | Android log compat; exit 1 if missing | [cli] `src/main.cpp:431-434` |
| `lib/arm64-v8a/libsqliteX.so` | sqlite for games with `libpairipcore.so` | [core] `src/minecraft_utils.cpp:640` |
| `lib/arm64-v8a/libjnivmsupport.so` | JNI support library | [cli] `src/jni/jni_support.cpp:181` |
| `lib/native/arm64-v8a/libfmod.dylib` | Host FMOD; failure is logged and the game falls back to the Android FMOD with SDL3 audio | [core] `src/minecraft_utils.cpp:66-88`; [cli] `src/main.cpp:447-455` |
| `gamecontrollerdb.txt` | Gamepad mappings (every match is loaded) | [cli] `src/window_callbacks.cpp:709` |

Search order for these files (`PathHelper::findDataFile`), first hit wins. [com] `src/path_helper.cpp:115-148`

1. If a data dir override is set (`-dd`, or the working-directory rule below): only `<data dir>/<file>`.
   Otherwise: `<folder of the client binary>/<file>`, then `~/Library/Application Support/mcpelauncher/<file>`.
2. Build-time `DEV_EXTRA_PATHS`. A source build with the default `ENABLE_DEV_PATHS=ON` sets it to the
   source tree's `mcpelauncher-mac-bin` and `<build>/gamecontrollerdb`, so a client run from its build
   folder finds these files with no install step. [man] `CMakeLists.txt:60-71`
3. `<dir>/mcpelauncher/<file>` for each data dir: other user Application Support folders, the app bundle's
   `Contents/Resources`, `/Library/Application Support`, then `XDG_DATA_DIRS`. [com] `src/path_helper_osx.mm:4-28`
4. `<folder of the client binary>/../share/mcpelauncher/<file>` (the `make install` layout:
   `install(DIRECTORY ... DESTINATION share/mcpelauncher)`). [man] `CMakeLists.txt:162`

Packaged builds turn dev paths off (`-DENABLE_DEV_PATHS=OFF`) and copy `share/` into the app's
`Contents/Resources`. [mb] `__main__.py:139,176`

### Working-directory rule

If the current directory contains `lib/<abi>/libminecraftpe.so`, the client treats the current directory as
the data dir (as if `-dd .` were given). Do not start the client from inside a game folder unless you mean
that. [com] `src/path_helper.cpp:19-22`

## The data folder (`-dd`)

Default: `~/Library/Application Support/mcpelauncher/` (Apple `NSApplicationSupportDirectory` plus
`mcpelauncher/`). [com] `src/path_helper_osx.mm:4-16`, `include/mcpelauncher/path_helper.h:45-49`; [wiki] `/faq/` ("Data Root", macOS).

| Path under the data dir | Written by | Content | Source |
|---|---|---|---|
| `games/com.mojang/` | Game | Android "storage directory": `minecraftpe/options.txt`, `minecraftWorlds/`, `resource_packs/` | [cli] `src/main.cpp:103-105`, `src/jni/jni_support.cpp:243`, `src/jni/main_activity.h:171-185`; [wiki] `/faq/` |
| `games/com.mojang/resource_packs/<folder>/` | Game, or the user | One installed resource pack per folder, each with a `manifest.json` (`header.name`, `header.uuid`, `header.version`), often `pack_icon.png` and `texts/en_US.lang`. bmac lists them (`bmac content packs`) | Folder name: plain string `resource_packs` in 1.26.71.1's `lib/arm64-v8a/libminecraftpe.so` (string search, 2026-12-21, next to `system_resource_packs`, `development_resource_packs`, `minecraftWorlds/`); not yet seen on disk, as no pack has been imported into a profile here |
| `games/com.mojang/behavior_packs/<folder>/` | Game, or the user | One installed behaviour pack per folder, laid out as a resource pack. bmac lists them (`bmac content packs`) | Folder name: plain string `behavior_packs` in the same library (same search, next to `system_behavior_packs`, `development_behavior_packs`); not yet seen on disk |
| `mcpelauncher-client-settings.txt` | Client | Client settings (ImGui, HUD, fullscreen, vsync, ...); see "Graphics settings" below | [cli] `src/settings.cpp:42-64` |
| `imgui.ini` | Client | ImGui window state | [cli] `src/imgui_ui.cpp:432` |
| `mods/` | User | Mods loaded at start (skipped with `--free-only`) | [cli] `src/main.cpp:496-500` |
| `proc/cpuinfo`, `sys/devices/system/cpu/{present,possible}` | Client | Fake Linux files the game reads; `/proc` and `/sys` are redirected here on macOS | [cli] `src/main.cpp:302-371,388-392` |
| `cll_events` | Client | Telemetry event queue | [cli] `src/xbox_live_helper.cpp:100` |
| `file_handler` | Client | IPC socket for file and URI import. Always in the default data dir, even with `-dd` | [cli] `src/main.cpp:199,632-639` |
| `gamecontrollerdb.txt` | User | Optional gamepad mappings | [cli] `src/window_callbacks.cpp:709`; [wiki] `/troubleshooting/` |

The game's `/data/data/...` paths are redirected into the data dir. [cli] `src/main.cpp:373-386`

The upstream UI keeps its own state under the same root: `versions/` (with `versions.ini`), `profiles/profiles.ini`,
`apks/`. [ui] `versionmanager.cpp:13,21`, `profilemanager.cpp:7,15`, `googleapkdownloadtask.cpp:84`

### Graphics settings

Checked with 1.26.71.1 on bmac-core `8e235c1` (S-18). Measurements and what bmac offers are in ADR-018; line numbers
here are that commit's client.

`mcpelauncher-client-settings.txt` is `key=value`, read once at start (`src/main.cpp:298`). Missing keys get their
default, so a file with one line is enough. The client writes the whole file when F11 is pressed
(`WindowCallbacks::setFullscreen`) or something in its menu bar is chosen, and keeps keys it does not know.

| Key | Default | Effect |
|---|---|---|
| `fullscreen` | `false` | Fullscreen from the start, by switching the screen to a mode without Retina: 1920 x 1200 on a 1800 x 1169 point screen |
| `videoMode` | empty | The mode for `fullscreen`, written `3024x1964 @ 120`. It must be one macOS lists by default; any other value is ignored |
| `vsync` | `true` | `false` lets the game draw more frames than the screen shows |
| `scale` | `1` | Size of the client's own overlays. Also the pixel density told to the game, which does not react to it |
| `enable_fps_hud` | `0` | `1` shows a frame counter, `2` only while the pointer is captured. `fps_hud_x` and `fps_hud_y` place it, from 0 to 1 |
| `enable_keystroke_hud` | `0` | A second overlay, for pressed keys, placed with `keystroke_hud_x` and `keystroke_hud_y`. Read in the source, not tried |

`games/com.mojang/minecraftpe/options.txt` is `key:value`. The game writes it after each start and on leaving its
settings screen.

| Key | Values | In the game's Video settings |
|---|---|---|
| `graphics_mode` | `0` Simple, `1` Fancy; the client turns any other value into `1` | Mode |
| `gfx_max_framerate` | Frames per second, `0` for unlimited | Framerate Limit |
| `gfx_viewdistance` | Blocks, 16 per chunk | Render Distance |
| `gfx_vsync`, `gfx_fullscreen` | `0`, `1` | Not shown, no effect |

## Cache folder (`-dc`)

Default: `~/Library/Caches/mcpelauncher/`. [com] `src/path_helper_osx.mm:29-37`, `include/mcpelauncher/path_helper.h:51-55`.
The client puts the telemetry cache in `cll/` there. [cli] `src/xbox_live_helper.cpp:101`

## Graphics libraries for game 1.26.10+ (macOS)

For game 1.26.10 and later the client looks for, relative to the folder of its own binary:

- `../Frameworks/mvk-angle/libEGL.dylib`
- `../Frameworks/mvk-angle/MoltenVK_icd.json`

If both exist it loads that `libEGL.dylib` (through the weak symbol `elg_lib`), sets `ANGLE_DEFAULT_PLATFORM=vulkan`
and `VK_ICD_FILENAMES` to the JSON file, and forces `graphics_mode` to 1 in `options.txt` if it was 2 or more
(Vibrant Visuals). If either is missing it logs `Failed to find one of '...' and '...'` and
`Expect seeing a black screen`. [cli] `src/main.cpp:250-275`

"Folder of its own binary" is the resolved path of the executable (`_NSGetExecutablePath` plus `realpath`),
so a symlink does not move it. [com] `src/path_helper.cpp:55-76`

The bedrock-mc fork adds `MCPELAUNCHER_ANGLE_DIR` to override this (see its env table). [bcli] `src/main.cpp:259-267`

Not found in the repos read: the code that consumes `elg_lib` (it is not in [gw], [cli] or [bcli]), and any
`mvk-angle` packaging step in [mb] at the commit read. S-1 must confirm both.

## bmac's launch files for 1.26.71.1, checked by hash (T-059)

bmac's recipe for 1.26.71.1 (crates/launcher-core/src/launch/recipe.rs) needs these files beyond the engine and the
version folder. `bmac launch <id> --check`, `bmac launch` and `--dry-run` refuse a missing file or one whose sha256
differs, naming its role and file name, never its path, and say to run `bmac launch-files fetch` (T-086). Paths
are under `<data dir>`.

| Role | Path | Checked by | Expected | Source of the value |
|---|---|---|---|---|
| graphics | `launch-files/mvk-angle/libEGL.dylib` | sha256 | `790a45539be9f94f27b9e145e1d73c00c69a8eeab65ccfc8b53a229a7af8010e` | latest-release.md, "The MoltenVK set" |
| graphics | `launch-files/mvk-angle/libGLESv2.dylib` | sha256 | `0450910c3570d2118a6de0cf24f247c215e1813be978fc0a367c0766149b0b92` | latest-release.md, "The MoltenVK set" |
| graphics | `launch-files/mvk-angle/libMoltenVK.dylib` | sha256 | `6979d03daad0474786d7601c835db2d6830dc50b47df9fdbce61acbabae60487` | latest-release.md, "The MoltenVK set" |
| graphics | `launch-files/mvk-angle/MoltenVK_icd.json` | sha256 | `578ff08cd0d8734619357541771a5abc9c3470ca300030219a971a9e9dbbe466` | latest-release.md, "The MoltenVK set" |
| compatibility mod | `launch-files/mods/libmcpelauncher-updates.so` | sha256 | `e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b` | compat-mod.md, "Release `bmac-1`" (1,002,672 bytes). S-11's build and any other are refused (T-082) |
| PlayFab | `launch-files/mods/patches/libPlayFabMultiplayer.so` | sha256 | `09265e74a9bff1b1b832a7c7f8338edc8951864ba4aa04e4b3fb5ba70e3c55ab` | latest-release-run.md, "Downloads" (PlayFab 1.9.5) |
| libmaesdk from 1.26.0.2 | `launch-files/substitutes/1.26.0.2/libmaesdk.so` | sha256 | `2f0c734b3596758303b5bc884c02cc85b659ac97a173470b4add83a757291c87` | latest-release-run.md, "Downloads"; fetched from version code 972600002 (latest-release.md, "What the public source does", step 5) |

Every file is looked for before any is hashed, so a missing file is reported without reading the others. A hashed
file's size is compared first (sizes from latest-release.md and ADR-015's table), so a file of another size is
refused as another build without being read. A real folder at the engine's `build/Frameworks/mvk-angle`, where bmac
links the checked graphics set, is refused as an unchecked graphics folder, since the client would load it instead. A running
game is reported before any file is read: `--check` names its profile, whichever profile was asked about. The wrong
PlayFab crashes the game without a clear error (ADR-011), which is why it is hashed rather than only looked for.

Debug builds only: `BMAC_LAUNCH_HASHES` names a file of `shasum -a 256` lines (`<sha256>  <path under the data
folder>`) that replaces the expected hash of each file it names. The CLI tests point it at hashes of their fixture
files. A line naming a file the recipe does not hash is refused.

Debug builds only: `BMAC_GAME_CLIENT` names, by absolute path, a compiled program that a launch starts in place of the
engine's client, with the same arguments, environment and log (T-061). The check then asks only for an installed
version, not for the engine, a recipe or the launch files. `BMAC_STAND_IN_CHECKS_FILES=1` beside it makes the check
also look at the launch files of a version with a recipe, and refuse a missing file, another build or a
`launch-files/mods/patches/v1.26.0.2` folder as it does for the engine's client; the engine is still not looked at,
and a version with no recipe is ready (T-091). Any other value, or the variable without `BMAC_GAME_CLIENT`, changes
nothing. A release build ignores both.

### Fetching them: `bmac launch-files fetch` (T-080, T-081, T-082, T-086)

`bmac launch-files fetch` (crates/launcher-core/src/launch_files) downloads the launch files bmac can fetch from
fixed release archives (ADR-015 decision 5, ADR-016). Its compiled sources table:

| Archive (downloaded as) | URL | Bytes | sha256 | Entry | Placed at, checked against the recipe |
|---|---|---|---|---|---|
| `PlayFabMultiplayer-1.9.5-android.zip` | `https://github.com/PlayFab/PlayFabMultiplayer/releases/download/v1.9.5/Microsoft.PlayFab.PlayFabMultiplayer.Cpp.AndroidRelease.zip` | 20,552,544 | `e70add39aac064af3f0d73844091d4ac60fea114256748ddd09e1e5ea0221541` | `bin/arm64-v8a/libPlayFabMultiplayer.so` | `launch-files/mods/patches/libPlayFabMultiplayer.so` (PlayFab row above) |
| `mvk-angle.zip` | `https://github.com/minecraft-linux/angle/releases/download/mvk-angle-exp1/mvk-angle.zip` | 9,464,213 | `0749de0e49e9322228e36bcf1b22109f9b18e4de45072929816c862a950a57e0` | `mvk-angle/libEGL.dylib`, `mvk-angle/libGLESv2.dylib`, `mvk-angle/libMoltenVK.dylib`, `mvk-angle/MoltenVK_icd.json` | the same paths under `launch-files/`, as one folder (the four graphics rows above) |
| `libmcpelauncher-updates-bmac-1.so` | `https://github.com/Riftal-Games/mcpelauncher-updates/releases/download/bmac-1/libmcpelauncher-updates.so` | 1,002,672 | `e86e24c3118686da3c41cb2bfc9994ddfdb3076252d97274dd189ec3c3b3420b` | none: a plain file, not a zip | `launch-files/mods/libmcpelauncher-updates.so` (compatibility mod row above) |

- The table holds archive hashes only. The hash and size an extracted file must have come from the recipe table
  above, so they live in one place.
- An archive whose files are all in place with the recipe's hash is skipped without a request. Otherwise it goes to
  `<data dir>/downloads/.launch-files/<archive>.part`, through the same download code as game versions: a later run
  resumes the `.part` with `Range`, and a dropped or stalled connection, or a 5xx answer, is retried twice in the
  same run, 2 s apart. If every attempt fails, the error is reported and the `.part` kept. The archive's size and
  sha256 are checked before it is opened, and a mismatch deletes the `.part`.
- Two recipes that expect different builds of one file are refused before anything is fetched.
- Only the named entries are read, each capped at the recipe's size; `mvk-angle.zip`'s `__MACOSX/` entries never
  are. A PlayFab entry is written to a temp file beside its target, checked against the recipe's sha256 and size,
  then renamed into place. The mod, a plain file, is copied the same way, as if it were a zip's one entry. The
  download is deleted afterwards, whether the files matched or not. Nothing is written outside `launch-files/` and
  `downloads/.launch-files/`, and never `launch-files/mods/patches/v1.26.0.2/`.
- The graphics set is placed as one folder. When any of the four files is missing or not the recipe's build, all
  four are written into `launch-files/.mvk-angle.fetch/` and checked; only when every one matches is that folder
  exchanged with `launch-files/mvk-angle` in one rename (`renameatx_np` with `RENAME_SWAP`), and the old one, now at
  the temp path, is deleted. A failure deletes the temp folder and leaves the previous `mvk-angle` as it was. If
  `mvk-angle` was a link, the link is replaced and the folder it pointed to is not touched. The engine's
  `build/Frameworks/mvk-angle` links to the path, so the swap keeps it valid. Anything left at the temp path, by a
  killed run or an old set that could not be deleted after the swap, is removed by the next run, even one that
  fetches nothing; failing to delete it does not fail the fetch.
- Requests go only to `github.com`, `release-assets.githubusercontent.com` and `objects.githubusercontent.com`
  (ADR-016, T-080 Log), over https; a redirect to any other host fails before it is followed.
- Output: a progress line per archive at most every 500 ms (`<archive>: <percent>% of <size> MB`), then `ready`. On
  failure, `bmac: <reason>` on stderr, never a URL, and exit 1.

Debug builds only: `BMAC_LAUNCH_SOURCES`, an absolute path to a JSON array in the table's shape, replaces it. Each
item is `{"name", "url", "size", "sha256", "folder"?, "entries": [{"entry", "file"}]}` for a zip, `file` being the
path under `launch-files/` of a file the recipe checks by hash, or `{"name", "url", "size", "sha256", "file"}` for a
plain file placed at that path; an item with both `file` and `entries`, or a plain file with `folder`, is refused.
`folder`, when given, is a plain folder name under `launch-files/` that the item replaces whole: each `file` must
sit directly in it, and the item must list every file in it that the recipe checks by hash. A file listed twice in
the table is refused. Its URLs' hosts become the allowed hosts, and their origins may be plain http. The CLI tests
point it at a mock server, with `BMAC_LAUNCH_HASHES` at their fixture files' hashes.

#### The substitute library from Google Play (T-086)

After the archives, `bmac launch-files fetch` places each library a recipe takes from another version, today
1.26.0.2's `libmaesdk.so` (ADR-015 decision 4), with the signed-in Google account:

- A library in place with the recipe's size and sha256 is skipped without opening the account or sending a request.
- Otherwise bmac asks Google Play for the delivery of the version code in the recipe (972600002 for 1.26.0.2), the
  same `delivery` call a version download makes. While Google asks for terms it stops with the terms message and
  sends no `acceptTos`; only `bmac google terms --accept` or the app's explicit step accepts them. A plan without
  the `config.arm64_v8a` split is refused as an unusable plan.
- From that split it reads only `lib/arm64-v8a/<library>`, by ranged requests carrying the plan's download cookie
  (`apk::remote::extract_entry`, T-084): one byte for the split's size, its last 64 KiB, the entry's local header,
  then the entry in 1 MiB reads. The base APK and the other splits are never requested, no version folder is made
  and nothing goes to `downloads/`. As for a version download, the split's URL and its redirects may name any host,
  over https.
- A `launch-files/substitutes` or `launch-files/substitutes/<version>` folder that is a symbolic link is refused
  before Google is asked or anything is written.
- The entry is written to `launch-files/substitutes/<version>/.<library>.fetch`, checked against the recipe's size
  and sha256, and only then renamed into place. A mismatch deletes the temp file and keeps whatever was in place.
- Signed out, the archives' files are still fetched; then it prints `bmac: a Google sign-in is needed for the rest
  of the launch files: libmaesdk from 1.26.0.2 (libmaesdk.so)` and exits 1, without asking Google anything.
- A progress line `libmaesdk.so: <percent>% of <size> MB` follows the library's own bytes; with a hash replaced by
  `BMAC_LAUNCH_HASHES`, whose lines carry no size, none is printed. No output or error holds a URL, the cookie or a
  token.

The source of a substitute is the recipe, not the sources table: `BMAC_LAUNCH_SOURCES` does not change it. Tests
point `BMAC_GOOGLE_BASE_URL` at a mock Google and use the in-memory token store.

## bmac's launch (T-055)

`bmac launch <profile id>` (crates/launcher-core/src/launch) starts the helper bundle's executable with
`-dg <data dir>/game-run/<version> -dd <data dir>/profile-data/<id> -dc <data dir>/game-cache/<id> -wt <profile name>
-ww 1280 -wh 720 -m <data dir>/launch-files/mods`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` under `<data dir>/game-xdg/`,
`DYLD_LIBRARY_PATH` and `ANGLE_DEFAULT_PLATFORM` removed, and the profile's data folder as working directory.
`--dry-run` prints all of it.

- **The mod through `-m`.** On 1.26.71.1 (2026-12-19) `-m <data dir>/launch-files/mods` loads the compatibility mod
  with its `patches/` folder: the log shows `[ModLoader] Loading mods from <data dir>/launch-files/mods/`, the
  linker loading `launch-files/mods/patches/libPlayFabMultiplayer.so` right after the mod, and
  `[ModLoader] Loaded 1 mods`. No `mods` link in the profile's data folder is needed.
- **Run folder.** The core's linker logs each library under its resolved path, so the libraries show as
  `versions/1.26.71.1/...`, except `libmaesdk.so`. The run folder links it to
  `launch-files/substitutes/<version>/libmaesdk.so` (T-085), kept outside any version folder, which an incomplete
  version would be deleted with, and outside `mods/`, which the mod loader reads. The 2026-12-19 run linked it from
  `versions/1.26.0.2/` and logged it there; a run with the new path has not been recorded.
- **Socket.** `file_handler` is created in `<data dir>/game-xdg/data/mcpelauncher/`, and
  `~/Library/Application Support/mcpelauncher` and `~/Library/Caches/mcpelauncher` were not created by the run.

## Example launch (for S-1)

A source build of either base, client run from the build tree (dev paths on, so the launcher data files are
found in the source tree), game 1.26.10 or later:

```sh
# Variables S-1 fills in. Nothing here is a personal path.
CORE_SRC=/path/to/mcpelauncher-manifest-checkout
CLIENT="$CORE_SRC/build/mcpelauncher-client/mcpelauncher-client"
# BMAC_GAME_DIR comes from .env.local, e.g. ~/Library/Application Support/mcpelauncher/versions/<name>

# The client looks for ../Frameworks/mvk-angle next to its own binary (see above).
ls "$(dirname "$CLIENT")/../Frameworks/mvk-angle/libEGL.dylib" \
   "$(dirname "$CLIENT")/../Frameworks/mvk-angle/MoltenVK_icd.json"

# Start from a folder that is not a game folder (working-directory rule).
cd "$HOME"
"$CLIENT" \
  -dg "$BMAC_GAME_DIR" \
  -dd "$HOME/Library/Application Support/mcpelauncher" \
  -ww 1280 -wh 720 \
  2>&1 | tee /tmp/bmac-client.log
```

- `-dd` here names the default data dir explicitly. A separate data dir for bmac is an M2 profile decision; with
  `-dd` set, launcher data files are found only in the data dir, `DEV_EXTRA_PATHS`, the system data dirs and
  `../share/mcpelauncher` (see the search order).
- Success log lines to wait for: `Game version: 1.26.x.y` (version read from `AndroidManifest.xml`),
  `Loaded Minecraft library`, then `Executing main thread`. [cli] `src/main.cpp:246,542,686`
- With the bedrock-mc fork and an ANGLE build elsewhere, the equivalent is
  `MCPELAUNCHER_ANGLE_DIR=<dir> MCPELAUNCHER_ANGLE_PLATFORM=vulkan VK_ICD_FILENAMES=<dir>/MoltenVK_icd.json "$CLIENT" -dg ...`.
  The fork does not set `VK_ICD_FILENAMES` on this path, so it must be passed. [bcli] `src/main.cpp:259-267`
- What the upstream UI runs, for comparison: `mcpelauncher-client-arm64-v8a -dg <versions/name>` plus
  `--free-only` without a verified licence, `-dd` for a custom profile data dir, `-ww/-wh`, `-tp`, `-m`, then
  any extra profile arguments and env vars. [ui] `gamelauncher.cpp:25-150,204-214`

## Docs that differ from source

- [wiki] `/source_build/launcher.html` lists `brew install cmake libpng openssl@1.1 qt@5`. The bedrock-mc
  build script uses `openssl@3 libpng libzip` and turns the UI off ([bmc] `scripts/build-macos-client.sh:4,9-14`);
  upstream's own macOS arm64 workflow clones OpenSSL 3.2 to build it ([mb] `.github/workflows/m1.yml:72`). S-1 owns this.
- [wiki] `/extra/extractor/` gives `mcpelauncher-extract <source .apk> <destination dir>`; the tool takes
  several APKs (base plus splits): `mcpelauncher-extract <apk-file> [<apk-file>+] <destination>`. [ext] `src/main.cpp:37-40`
- [wiki] `/faq/` and `/troubleshooting/` do not document any client flag except `-dg`, and no client
  environment variable. This page is from source only.
- The manifest README says macOS arm64 runs game 1.19.70 to 1.21.73 ([man] `README.md`, requirements
  table), but the client at the same commit already has the 1.26.10+ MoltenVK path ([cli] `src/main.cpp:250-275`).
