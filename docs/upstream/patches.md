# Patches to upstream

Every change bmac-core carries on top of its upstream base (minecraft-linux/mcpelauncher-manifest `ng` at
`fb58aa2`). One concern per commit, so rebases stay cheap.

The submodules are not forked. A change to one is a patch file in bmac-core under `patches/<submodule path>/`,
applied by bmac-core's `bmac-prepare.sh` after the submodules are checked out (`scripts/fetch-core.sh` runs it).
Each patch file starts with what it changes and why. The commits are on bmac-core's branches `task/T-050` and
`task/T-051`.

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

None of these is upstream. Offering them there is a public post and Nasir's call (ADR-014, option C).

Not carried: the spikes' logging and tracing, and S-12's `getauxval` CPU feature bits (ADR-012 follow-up 1), which
was in the scratch build that loaded the world but is not one of the fixes ADR-013 and ADR-014 name.
