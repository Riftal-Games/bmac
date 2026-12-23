# ADR-017: Which upstream engine commits bmac takes before Minecraft 1.27

Status: accepted for now, before 1.27 (Nasir's go-ahead for T-128 and T-129, 2026-12-23); question 1, scrolling, is open
Date: 2026-12-23
Spike: S-17 (docs/tasks/S-17-prepare-1-27.md)

## Context

1.26.71.1 is the newest release, and bmac plays it. Upstream has started on the 1.27 betas. This page says which of
its new commits bmac's engine takes now, checked with 1.26.71.1 only: no 1.27 file is on disk, and Nasir decided to
wait for the release.

Compared on 2026-12-23: bmac-core `0f6d546` (`core.lock`) against minecraft-linux/mcpelauncher-manifest `ng`
`961461ed`. That commit is the only one bmac-core lacks, and it moves four pins:

| Submodule | Upstream's new pin | Commits bmac lacks |
|---|---|---|
| mcpelauncher-client | `c96e2b86` | 4 |
| mcpelauncher-core | `4fc11a6b` | 3 |
| mcpelauncher-linker | `d454eef1` (branch `ng`) | 1 |
| libc-shim | `72cb73d0` | 0; bmac is one fix ahead of it |

## Decision

| Commit | What it changes | Does 1.26.71.1 reach it on macOS arm64? | Conflict with patches.md | |
|---|---|---|---|---|
| client `ea81cad4` | Adds a `doRequestAsync` that takes a second number, which upstream guesses is a timeout and ignores. Upstream says the 27.0 betas call it | No. The game's HTTP library holds only the one-number signature `(J)V`, and only that one was called | None; applies cleanly beside `getTotalSpace` | **Take** |
| client `74a53e84` | Scrolling: movements under about a quarter of a notch are added up until they make one, and every event sent to the game is one step | Yes, on every scroll | None textually | **Wait** (below) |
| client `08d61112` | Sets up the newer text input only from 1.26.50 on; upstream saw it break typing on 1.26.33.1 | The condition is true, so it does the same as before and logs one line more | None; the T-071 exit code is elsewhere in the file | **Take** |
| client `c96e2b86` | "fix compile": removes a debugging dump of all Java classes that ran each time the game releases the mouse pointer, and rewrites one line of `74a53e84` | Yes: on opening the inventory or chat, for example | None with bmac's. Without `74a53e84` its scrolling line conflicts; keep bmac's code there | **Take** the `main_activity.cpp` part |
| core `6a5eccf0` | Adds the 26.70 start-up fault repair for Linux x86_64. On macOS arm64 the existing repair now runs only for signal 11 (SIGSEGV), not for every caught signal | Yes, at each start | None; `bc95ecb` is elsewhere in `minecraft_utils.cpp` | **Take** |
| core `b6ae1d93` | Moves the Linux arm64 repair into the crash handler and removes the old one | No: Linux only | None | **Take** with `6a5eccf0` |
| core `4fc11a6b` | Registers that Linux arm64 repair | No: Linux only | None | **Take** with `6a5eccf0` |
| linker `d454eef1` | Uses the system's `linux/types.h` on Linux | No: Linux only | None | **Skip** |
| manifest `961461ed` | The four pins above | Pins only | Would replace bmac's own pins | **Skip**; the rows above cover it |

- The three core commits go together. `crash_handler.cpp` is where upstream puts its start-up repairs, so a repair for
  1.27 should then apply without a conflict.
- `b6ae1d93`, `4fc11a6b` and `d454eef1` change nothing in bmac's build: built one after another, all 616 object files
  and the client were byte-identical before and after each.
- `d454eef1` would cost a linker commit and a pin for no effect. T-129 is therefore about mcpelauncher-core only.

### Why the scrolling commit waits

It calms a trackpad and slows down a slowly turned mouse wheel. The game takes about one step per event whatever the
size, so bmac today turns every small movement into a full step. Measured with the same events sent to both builds
(pixels of a 2560x1440 frame):

| Events | Today (`0f6d546`) | With `74a53e84` |
|---|---|---|
| Hotbar, 3 events of 1.0 | 3 slots | 3 slots |
| Hotbar, 3 events of 0.1 | 3 slots | 1 slot |
| Creative inventory, 1 event of 1.0 | 75 px | 70 px |
| Creative inventory, 3 events of 0.1 | 211 px | 70 px |
| 4 events of 0.3 | 4 steps (hotbar) | 4 steps (inventory) |

macOS makes wheel notches smaller when the wheel turns slowly.
[Ghostty](https://github.com/ghostty-org/ghostty/commit/3fb17dc802c77f3c6280245b793e84f64d7d2e11) reports 0.1
for a slow notch. bmac's window library passes a wheel's value on unscaled (`cocoa_window.m`, `scrollWheel:`), so
with this commit a slow wheel would need three notches per step, against T-128's "one step per notch". The scroll
callback does not say whether a wheel or a trackpad sent the event, so a rule that suits both needs a change below the
client, or a guess from the size. The commit is not needed for 1.27.

## Evidence

Scratch builds with the flags of `scripts/fetch-core.sh`, a test data folder, no account signed in.

- **All eight submodule commits** applied without a conflict. `scripts/smoke-launch.sh` on 1.26.71.1:

  ```text
  smoke-launch: the game rendered (client pid 86903)
  SKIP screenshot: screencapture failed (no Screen Recording permission?)
  PASS smoke-launch: profile p1 rendered and stopped
  ```

- **The same without `74a53e84`**, which is what the table takes plus the no-effect `d454eef1`:

  ```text
  smoke-launch: the game rendered (client pid 88018)
  SKIP screenshot: screencapture failed (no Screen Recording permission?)
  PASS smoke-launch: profile p1 rendered and stopped
  ```

The checks in the running game used two more builds, today's engine and the one with all eight commits. Both also
carried scratch code that logs, saves frames, and feeds mouse, wheel and key events in where the window's callbacks
arrive. A creative world was created on the second, saved by Stop and reopened on the first.

| Commit | Check | Result |
|---|---|---|
| `74a53e84` | Hotbar and creative inventory | Table above |
| `c96e2b86` | Time spent in the pointer release, 4 today and 3 with it | 8.4 to 9.3 ms today, 1 µs or less with it. 8 ms is half a frame at 60 fps |
| `6a5eccf0` | The start-up fault | Arrives as signal 11, at the same address in both builds, and is repaired. The build without `74a53e84` ran on past it |
| `6a5eccf0` | `kill -SEGV` on that build | `Signal 11 received`, a backtrace, exit code 11. The lines T-143 reads are unchanged |
| `ea81cad4` | HTTP requests | The one-number call is used; the world loads, which needs them (ADR-014) |
| `08d61112` | Text in the chat box | Logs `using textinput connection`; typed text appears after a click in the box |

In both builds, text sent after opening chat with T was dropped. On the build with all eight commits it appeared once
the box was clicked; a click was not tried on today's engine. The drop is not from these commits. Whether a real keyboard shows it was not checked.

## Consequences

- T-128 takes `ea81cad4`, `08d61112` and the `main_activity.cpp` part of `c96e2b86`. T-129 takes the three core
  commits. Only `c96e2b86` improves 1.26.71.1; the others prepare.
- If a later release's start-up fault arrives as another signal, such as SIGBUS, `6a5eccf0` keeps the repair from
  running. Look at the signal number first when 1.27 stops at start.
- T-128's scrolling check stays as written: it holds today and is what `74a53e84` has to pass.

## Not checked

- A real mouse wheel or trackpad. The events above are synthetic and skip the window library.
- `ea81cad4` against anything that calls it. Compiling and registering it is all 1.26.71.1 can show.
- A world on the build without `74a53e84`; the world was loaded with all eight commits.

## Unknown until a 1.27 file is on disk

- Whether the release still calls the two-number `doRequestAsync`, what the second number means, and whether ignoring
  it matters.
- Which other Java methods it calls that the client lacks, as `getTotalSpace` was for 1.26.71.1.
- Whether the start-up fault is still there, with the same instructions and signal.
- Whether the names the engine hooks still exist (`webrtc::`, the `Java_com_xbox_httpclient_*` entry points).
- Whether 1.26.0.2's `libmaesdk.so`, PlayFab 1.9.5 and the compatibility mod still fit, and which new GL functions
  with stack arguments it uses (gl-stack-arguments.md).
- Whether it reads scroll sizes differently, which would change the answer on `74a53e84`.

## Questions for Nasir

1. **Scrolling.** With a wheel mouse, if you have one: turn the wheel one slow notch at a time over the hotbar. Does it
   move one slot per notch today? With a trackpad: does the hotbar move too fast? If the trackpad bothers you, bmac
   needs its own rule for the two devices instead of `74a53e84`; if not, `74a53e84` can be dropped.
2. **When.** Take the commits now (T-128, T-129), or together with 1.27? Recommended: now, so that 1.27 starts from an
   engine already checked on 1.26.71.1.
