# Patches to upstream

Every change bmac-core carries on top of its upstream base (minecraft-linux/mcpelauncher-manifest `ng` at
`fb58aa2`). One concern per commit, so rebases stay cheap.

The submodules are not forked. A change to one is a patch file in bmac-core under `patches/<submodule path>/`,
applied by bmac-core's `bmac-prepare.sh` after the submodules are checked out (`scripts/fetch-core.sh` runs it).
Each patch file starts with what it changes and why. The commits are on bmac-core's branch `task/T-050`.

| Commit | Repo / submodule | Files | Reason |
|---|---|---|---|
| `fe40167` | bmac-core (submodule pins) | `mcpelauncher-core` to `5ef097d`, `libc-shim` to `72cb73d`, `mcpelauncher-client` to `61d957e` | Upstream `master` heads. Game 1.26.x needs them (`pthread_sigmask`, the 1.26 fault repair). ADR-010 follow-up 2 |
| `1ae00fa` | bmac-core | `bmac-prepare.sh`, `README.md` | Checks the submodules out from their upstream owners (the fork cannot resolve upstream's relative URLs) and applies `patches/` |
| `d9d5cee` | mcpelauncher-linker/bionic | `patches/mcpelauncher-linker/bionic/01-writable-segment-page-rounding.patch` (`linker/linker_phdr.cpp`) | On macOS arm64 the remap of a writable segment ran one 16 KiB page too far and took the execute permission from code placed after the data; 1.26.x libraries crashed while loading. ADR-010 follow-up 1 |
| `f69d812` | mcpelauncher-client | `patches/mcpelauncher-client/01-get-total-space.patch` (`src/jni/main_activity.h`, `src/jni/jni_descriptors.cpp`) | `MainActivity.getTotalSpace(String)` was missing, so 1.26.71.1 was told the disk holds 0 bytes and could not create a world. ADR-013 |
| `ab6db91` | mcpelauncher-core, mcpelauncher-client | `patches/mcpelauncher-core/01-webrtc-ifaddrs-hook-names.patch` (`src/minecraft_utils.cpp`), `patches/mcpelauncher-client/02-webrtc-debug-names.patch` (`src/main.cpp`) | 1.26.71.1 renamed `rtc::` to `webrtc::`; the `getifaddrs`/`freeifaddrs` replacement and the `--webrtc-debug` lookups go by mangled name and were dropped without an error. ADR-013 |
| `8def206` | libc-shim | `patches/libc-shim/01-macos-condvar-monotonic-clock.patch` (`src/pthreads.cpp`) | macOS has no `pthread_condattr_setclock`: a `CLOCK_MONOTONIC` condition variable compared its deadline with the wall clock, so every bounded wait returned at once. Affects every game version on macOS. ADR-013 |
| `46e89d4` | mcpelauncher-client | `patches/mcpelauncher-client/03-httpclient-jni-binding.patch` (`src/main.cpp`) | The `Java_com_xbox_httpclient_*` entry points were bound to the PlayFab library's copy instead of the game's `libHttpClient.Android.so`, so no HTTP request completed and 1.26.71.1 timed out joining its own world. ADR-014 |

None of these is upstream. Offering them there is a public post and Nasir's call (ADR-014, option C).

Not carried: the spikes' logging and tracing, and S-12's `getauxval` CPU feature bits (ADR-012 follow-up 1), which
was in the scratch build that loaded the world but is not one of the fixes ADR-013 and ADR-014 name.
