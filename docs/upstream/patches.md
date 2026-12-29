# Changes to upstream

Every change bmac's engine carries on top of its upstream base (minecraft-linux/mcpelauncher-manifest `ng` at
`fb58aa2`). One concern per commit.

The submodules are Riftal-Games repositories (core-build.md, "Engine repositories"). A change to one is a commit on
that repository's `bmac` branch, and bmac-core pins the branch's head. The commits in bmac-core itself are on its
default branch `ng`.

## Changes in the submodules

| Repository (`bmac` branch) | Commit | Files | Reason |
|---|---|---|---|
| android_bionic | `0b86e93` | `linker/linker_phdr.cpp` | On macOS arm64 the remap of a writable segment ran one 16 KiB page too far and took the execute permission from code placed after the data; 1.26.x libraries crashed while loading. ADR-010 follow-up 1 |
| mcpelauncher-linker | `f9d3d7e` | `.gitmodules` | `bionic` and `core` come from Riftal-Games/android_bionic and Riftal-Games/android_core (T-053) |
| mcpelauncher-linker | `a75c8c3` | `bionic` pin | Moves `bionic` to android_bionic's `bmac` branch, which has the fix above (T-053) |
| mcpelauncher-client | `fa51786` | `src/jni/main_activity.h`, `src/jni/jni_descriptors.cpp` | `MainActivity.getTotalSpace(String)` was missing, so 1.26.71.1 was told the disk holds 0 bytes and could not create a world. ADR-013 |
| mcpelauncher-client | `8a29b69` | `src/main.cpp` | 1.26.71.1 renamed `rtc::` to `webrtc::`; the `--webrtc-debug` lookups go by mangled name and were dropped without an error. ADR-013 |
| mcpelauncher-client | `69400ed` | `src/main.cpp` | The `Java_com_xbox_httpclient_*` entry points were bound to the PlayFab library's copy instead of the game's `libHttpClient.Android.so`, so no HTTP request completed and 1.26.71.1 timed out joining its own world. The library is opened with bionic's `RTLD_NOLOAD`, so only a copy the game loaded is used. ADR-014 |
| mcpelauncher-client | `a2c06f7` | `src/main.h`, `src/main.cpp`, `src/fake_looper.cpp` | `--window-title` (`-wt`) sets the game window's title, which was fixed to "Minecraft", for bmac to pass the profile's name (T-049, T-051) |
| mcpelauncher-client | `2dc3a61` | `src/main.h`, `src/main.cpp`, `src/imgui_ui.cpp` | The in-window "File Mods View Video Help" strip is hidden unless `--menubar` (`-mb`) is given. It is the engine's developer UI, drawn over the game (T-051) |
| mcpelauncher-client | `a9ffdf2` | `src/xal_webview_qt.cpp` | The sign-in window's stdout was read once, 1024 bytes at most, so a longer result or one in two writes was cut. stdout and stderr are read together to end of file (T-053; xbox-sign-in.md) |
| mcpelauncher-client | `1c3a3ec` | `src/xal_webview_qt.cpp` | A `poll` error other than an interrupted call ended the read loop and the partial output was taken for the result. It raises an error with the reason, after stopping and reaping the helper (T-053 review) |
| mcpelauncher-client | `17d59f7` | `src/xal_webview_qt.cpp` | Error text that reaches the game log quoted the helper's stdout, which is the sign-in result. It gives the exit status and stderr only; an interrupted `waitpid` is retried, a helper killed by a signal is a failure, and a failed `execv` reports on stderr (T-053 review) |
| mcpelauncher-client | `5ad2096` | `src/jni/jni_support.cpp` | A second request to exit the game is ignored. The game answers the activity's stop callbacks by finishing its activity, which requests the exit again; when the first request did not come from the game, a second round of pause, stop and destroy callbacks reached an activity that was already destroyed (T-071) |
| mcpelauncher-client | `48b9d7d` | `src/quit_signal.h`, `src/quit_signal.cpp`, `src/main.cpp`, `src/fake_looper.cpp`, `CMakeLists.txt` | SIGTERM quits the game. SDL's audio start-up takes SIGTERM for its event queue when no handler is set and nothing reads that queue, so the signal was dropped and bmac's Stop was always a kill. The client's own handler records the signal and the looper requests the exit between frames: the activity's pause, stop and destroy callbacks run and the client exits 0 (T-071; client-cli.md, "Signals") |
| mcpelauncher-client | `ad61496` | `src/quit_signal.cpp` | The SIGTERM request is taken with an atomic exchange, so two looper threads polling at once cannot both ask the game to quit (T-071 review) |
| mcpelauncher-client | `fc54b1d` | `src/window_callbacks.cpp` | Closing the game window saves the game. Cmd+Q, the close button and the menu's Quit reach `WindowCallbacks::onClose`, which was `_Exit(0)`: the activity's callbacks never ran, so the world was not saved. It requests the exit the way SIGTERM does, and the old `_Exit(0)` runs 10 s later as the fallback for a game that no longer turns its looper (T-072; client-cli.md, "Signals") |
| mcpelauncher-client | `8aad4b9` | `src/fake_egl.cpp` | `glCopyImageSubData` and its EXT and OES names take seven arguments on the stack. The game puts them 8 bytes apart, macOS arm64 reads them 4 bytes apart, so the copy into the screenshot's read-back texture copied nothing and world previews were saved magenta. The game gets a function that takes its layout (T-100; world-preview.md) |
| mcpelauncher-client | `3d102f0` | `src/fake_egl.cpp` | `glBlitFramebuffer`, `glTexSubImage3D` and `glCompressedTexSubImage3D`, under each of their names, take two or three arguments on the stack and had the same mismatch: the host answered with a GL error and changed nothing. One template now makes the wrappers for these and for `glCopyImageSubData` (T-121; gl-stack-arguments.md) |
| mcpelauncher-client | `5139aef` | `src/jni/jni_descriptors.cpp`, `src/jni/lib_http_client.h`, `src/jni/lib_http_client.cpp` | Upstream `ea81cad4`. The 27.0 betas call `doRequestAsync` with a second number, which upstream takes for a timeout and ignores. 1.26.71.1 calls only the one-number form. No conflict: `getTotalSpace` is elsewhere in the descriptors (T-128; ADR-017) |
| mcpelauncher-client | `1c13731` | `src/jni/jni_support.cpp` | Upstream `08d61112`. The newer text input is set up only from 1.26.50 on, because upstream saw it break typing on 1.26.33.1. 1.26.71.1 does the same as before and logs `using textinput connection`. No conflict: the T-071 exit handling is elsewhere in the file (T-128; ADR-017) |
| mcpelauncher-client | `7cfad0b` | `src/jni/main_activity.cpp` | Upstream `c96e2b86`, the `main_activity.cpp` part only. Removes a debugging dump of all Java classes, about 8 ms each time the game releases the mouse pointer. Conflict in `src/window_callbacks.cpp`, where it edits a line of the scrolling commit `74a53e84`: settled with bmac's code, because that commit is not taken, so the file is unchanged and the saving window close (T-072) with it (T-128; ADR-017) |
| mcpelauncher-client | `2d50bc6` | `src/input_command.h`, `src/input_command.cpp`, `src/input_socket.h`, `src/input_socket.cpp`, `test/input_socket_test.cpp`, `CMakeLists.txt` | The input socket as a class of its own: an owner-only Unix socket for one program of the same user, its line protocol, and the count of what the program and the person hold. No thread. `ninja input-socket-test` builds its test, which the normal build leaves out (T-168) |
| mcpelauncher-client | `16f70f4` | `src/main.cpp`, `src/fake_looper.cpp`, `src/window_callbacks.h`, `src/window_callbacks.cpp`, `CMakeLists.txt` | `--input-socket` (`-is`) puts it to use, so another program can play while the window is behind others. The lines go to the `WindowCallbacks` functions the window's events reach, after them and on their thread. A path that breaks a rule ends the client before the game starts ([client-cli.md](client-cli.md), "The input socket"; T-168) |
| mcpelauncher-client | `30d08f9` | `src/input_socket.h`, `src/input_socket.cpp`, `test/input_socket_test.cpp` | One poll of the socket reads at most 64 KiB and accepts at most 4 connections, and connections and refused lines get at most 10 log lines a second each. A program that sent without a newline, or connected and left in a loop, kept the poll from returning, and the game stood still (T-168 review) |
| mcpelauncher-client | `c7b855b` | `src/input_socket.cpp`, `test/input_socket_test.cpp` | `SO_NOSIGPIPE` is set on the listener, which connections inherit it from. macOS refuses it on a connection whose program has already left, and the first answer raised SIGPIPE (T-168 review) |
| mcpelauncher-client | `b158fe1` | `src/input_socket.cpp`, `test/input_socket_test.cpp` | A point at the window's width or height is outside it and is refused (T-168 review) |
| mcpelauncher-core | `bc95ecb` | `src/minecraft_utils.cpp` | 1.26.71.1 renamed `rtc::` to `webrtc::`; the `getifaddrs`/`freeifaddrs` replacement goes by mangled name and was dropped without an error. ADR-013 |
| mcpelauncher-core | `95101f7` | `src/crash_handler.cpp`, `src/minecraft_utils.cpp` | Upstream `6a5eccf0`. On macOS arm64 the 26.70 start-up fault repair runs for signal 11 (SIGSEGV) only, not for every caught signal; 1.26.71.1's fault arrives as 11. Adds the same repair for Linux x86_64, which bmac does not build. If a later release stops at start, check the signal number first. No conflict: `bc95ecb` is elsewhere in `minecraft_utils.cpp` (T-129; ADR-017) |
| mcpelauncher-core | `d779b3b` | `src/crash_handler.cpp`, `src/minecraft_utils.cpp` | Upstream `b6ae1d93`. Moves the Linux arm64 repair into the crash handler and removes the old one. The macOS arm64 objects are byte-identical; taken so that upstream's next start-up repair applies without a conflict (T-129; ADR-017) |
| mcpelauncher-core | `d68285f` | `src/crash_handler.cpp` | Upstream `4fc11a6b`. Registers that Linux arm64 repair. The macOS arm64 objects are byte-identical (T-129; ADR-017) |
| libc-shim | `89cbdd5` | `src/pthreads.cpp` | macOS has no `pthread_condattr_setclock`: a `CLOCK_MONOTONIC` condition variable compared its deadline with the wall clock, so every bounded wait returned at once. Affects every game version on macOS. ADR-013 |

Each `bmac` branch, and the default branch of every other repository, also carries one commit that adds the
README note about where the repository comes from.

## Changes in bmac-core

| Commit | Repo / submodule | Files | Reason |
|---|---|---|---|
| `fe40167` | bmac-core (submodule pins) | `mcpelauncher-core` to `5ef097d`, `libc-shim` to `72cb73d`, `mcpelauncher-client` to `61d957e` | Upstream `master` heads. Game 1.26.x needs them (`pthread_sigmask`, the 1.26 fault repair). ADR-010 follow-up 2 |
| `1ae00fa` | bmac-core | `bmac-prepare.sh`, `README.md` | Checks the submodules out from their upstream owners (the fork cannot resolve upstream's relative URLs) and applies `patches/` |
| `d9d5cee` | mcpelauncher-linker/bionic | `patches/mcpelauncher-linker/bionic/01-writable-segment-page-rounding.patch` (`linker/linker_phdr.cpp`) | On macOS arm64 the remap of a writable segment ran one 16 KiB page too far and took the execute permission from code placed after the data; 1.26.x libraries crashed while loading. ADR-010 follow-up 1 |
| `f69d812` | mcpelauncher-client | `patches/mcpelauncher-client/01-get-total-space.patch` (`src/jni/main_activity.h`, `src/jni/jni_descriptors.cpp`) | `MainActivity.getTotalSpace(String)` was missing, so 1.26.71.1 was told the disk holds 0 bytes and could not create a world. ADR-013 |
| `ab6db91` | mcpelauncher-core, mcpelauncher-client | `patches/mcpelauncher-core/01-webrtc-ifaddrs-hook-names.patch` (`src/minecraft_utils.cpp`), `patches/mcpelauncher-client/02-webrtc-debug-names.patch` (`src/main.cpp`) | 1.26.71.1 renamed `rtc::` to `webrtc::`; the `getifaddrs`/`freeifaddrs` replacement and the `--webrtc-debug` lookups go by mangled name and were dropped without an error. ADR-013 |
| `8def206` | libc-shim | `patches/libc-shim/01-macos-condvar-monotonic-clock.patch` (`src/pthreads.cpp`) | macOS has no `pthread_condattr_setclock`: a `CLOCK_MONOTONIC` condition variable compared its deadline with the wall clock, so every bounded wait returned at once. Affects every game version on macOS. ADR-013 |
| `46e89d4` | mcpelauncher-client | `patches/mcpelauncher-client/03-httpclient-jni-binding.patch` (`src/main.cpp`) | The `Java_com_xbox_httpclient_*` entry points were bound to the PlayFab library's copy instead of the game's `libHttpClient.Android.so`, so no HTTP request completed and 1.26.71.1 timed out joining its own world. ADR-014 |
| `534bbfb` | bmac-core | `README.md`, `patches/mcpelauncher-client/02-webrtc-debug-names.patch`, `03-httpclient-jni-binding.patch` | The README said to write a submodule's whole diff over a patch file, which merges two patches on one file. Patches are written from one commit each in the submodule; the two `main.cpp` patches got the index lines and hunk header that gives. No code change. T-050 review |
| `938a7a4` | mcpelauncher-client | `patches/mcpelauncher-client/03-httpclient-jni-binding.patch` (`src/main.cpp`) | The binding opened `libHttpClient.Android.so` by name, which could load a copy the game never asked for. It passes bionic's `RTLD_NOLOAD` (`0x4`; the host's value differs on macOS), so only a copy the game loaded is used. T-050 review |
| `62eb515` | bmac-core | `bmac-prepare.sh` | Stops when a `patches/<dir>` is not a submodule's root; git would apply the patch to the repository around the folder. T-050 review |
| `abf1dc9` | mcpelauncher-client | `patches/mcpelauncher-client/04-window-title.patch` (`src/main.h`, `src/main.cpp`, `src/fake_looper.cpp`) | `--window-title` (`-wt`) sets the game window's title, which was fixed to "Minecraft", for bmac to pass the profile's name (wired in the M1 launch task; T-049, T-051) |
| `7340a11` | mcpelauncher-client | `patches/mcpelauncher-client/05-menubar-flag.patch` (`src/main.h`, `src/main.cpp`, `src/imgui_ui.cpp`) | The in-window "File Mods View Video Help" strip is hidden unless `--menubar` (`-mb`) is given. It is the engine's developer UI, drawn over the game (T-051) |
| `02d2ccd` | bmac-core | `README.md` | The fork's own README: what it is and adds, tested game versions, the macOS build, how to change a patch. Upstream's version table and bug list are linked, not copied (T-051) |
| `47d4314` | bmac-core | `README.md`, `patches/mcpelauncher-client/04-window-title.patch` (description only) | Wording: neither repository holds the extra files 1.26.71.1 needs, no release is supported yet, and bmac does not pass the title yet. No code change (T-051 review) |
| `59d9502` | bmac-core | `.gitmodules` | Every submodule URL is absolute and names Riftal-Games, so a plain `git submodule update --init --recursive` works (T-053) |
| `cd56fbb` | bmac-core | `.gitmodules`, `mcpelauncher-linux-bin` | The Linux support libraries are not used on macOS, and that repository's history holds FMOD binaries (T-053) |
| `1563d82` | bmac-core (submodule pin) | `mcpelauncher-mac-bin` to `9235c29` | Riftal-Games/mcpelauncher-mac-bin: upstream's `24794e3` files without `libfmod.dylib`. FMOD is proprietary (ADR-005 question 5); the client uses the game's own audio library (T-053) |
| `65d4b9f` | bmac-core | pins of `mcpelauncher-client` (`8e5b290`), `mcpelauncher-core` (`68b84b8`), `libc-shim` (`d00b26b`), `mcpelauncher-linker` (`c04f6aa`); `patches/` and `bmac-prepare.sh` removed | The patch files are commits on the `bmac` branches above, so nothing is left to apply (T-053) |
| `7ca5bca` | bmac-core | `README.md` | Describes the Riftal-Games submodules and the `bmac` branches in place of the patch table and the prepare script (T-053) |
| `3861317` | bmac-core (submodule pin) | `mcpelauncher-client` to `17d59f7` | The two review fixes to the sign-in window reader above (T-053 review) |
| `b44f5d9` | bmac-core (submodule pin) | `mcpelauncher-mac-bin` to `8ed0b07` | Its README says that it replaces upstream's; no library changes (T-053 review) |
| `78b6289` | bmac-core | `README.md` | "No submodule is fetched from the upstream owners": configuring the build still downloads the GLFW archive (T-053 review) |
| `7a465a5` | bmac-core (submodule pin) | `mcpelauncher-client` to `48b9d7d` | The two changes above that make SIGTERM quit the game (T-071) |
| `6c15999` | bmac-core | `README.md` | Lists the SIGTERM quit among the client's changes (T-071) |
| `a4498cf` | bmac-core (submodule pin) | `mcpelauncher-client` to `ad61496` | The atomic SIGTERM request above (T-071 review) |
| `5a81fa9` | bmac-core (submodule pin) | `mcpelauncher-client` to `fc54b1d` | The saving window close above (T-072) |
| `e4ea80c` | bmac-core | `README.md` | Lists the saving window close among the client's changes (T-072) |
| `c05df29` | bmac-core (submodule pin) | `mcpelauncher-client` to `8aad4b9` | The texture copy fix above (T-100) |
| `0d1f1fa` | bmac-core | `README.md` | Lists the texture copy fix among the client's changes (T-100) |
| `2ec882d` | bmac-core (submodule pin) | `mcpelauncher-client` to `3d102f0` | The stack argument fix for blits and 3D texture updates above (T-121) |
| `0f6d546` | bmac-core | `README.md` | Lists that fix among the client's changes (T-121) |
| `7b0626f` | bmac-core (submodule pin) | `mcpelauncher-client` to `7cfad0b` | The three upstream commits taken before Minecraft 1.27 above (T-128) |
| `8e235c1` | bmac-core | `README.md` | Lists them among the client's changes (T-128) |
| `4af7e09` | bmac-core (submodule pin) | `mcpelauncher-core` to `d68285f` | The three upstream commits taken before Minecraft 1.27 above (T-129) |
| `04160fe` | bmac-core | `README.md` | Lists them among the core's changes (T-129) |
| `c576b03` | bmac-core (submodule pin) | `mcpelauncher-client` to `16f70f4` | The input socket above (T-168) |
| `6934610` | bmac-core | `README.md` | Lists it among the client's changes (T-168) |
| `9b29645` | bmac-core (submodule pin) | `mcpelauncher-client` to `b158fe1` | The three review fixes to the input socket above (T-168 review) |

The rows from `1ae00fa` to `47d4314` that name `bmac-prepare.sh` or a file under `patches/` are the history of
those changes as patch files; `65d4b9f` removes both.

The rows that name an upstream commit come from there (ADR-017). None of the others is upstream, and none will be
offered there: bmac maintains its own engine (T-053, "Decided").

Not carried: the spikes' logging and tracing, and S-12's `getauxval` CPU feature bits (ADR-012 follow-up 1), which
was in the scratch build that loaded the world but is not one of the fixes ADR-013 and ADR-014 name.
