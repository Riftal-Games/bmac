# Loading the latest release's own PairIP-protected libraries (1.26.71.1)

Why the game's own `libmaesdk.so` and `libPlayFabMultiplayer.so` still will not load under bmac-core, and what
Google Play's PairIP protection asks the system for while loading them, found in spike S-12 on 2026-12-18 (Apple
M2 Max, macOS 27.2.1). The decision and options are in
[ADR-012](../decisions/ADR-012-own-protected-libraries.md); the groundwork is
[ADR-010](../decisions/ADR-010-latest-release.md) / [latest-release.md](latest-release.md) (S-10) and
[ADR-011](../decisions/ADR-011-latest-release-run.md) / [latest-release-run.md](latest-release-run.md) (S-11).

Result in one line: **PairIP's per-library start-up program runs and returns, but withholds the protected import
fixups (188 slots in `libmaesdk.so`, 134 in `libPlayFabMultiplayer.so`), so the first call through an unfixed slot
faults; feeding PairIP the Android inputs it probes (CPU feature bits, a running `libpairipcore` with its
`JNI_OnLoad`) was necessary-looking but not sufficient, because PairIP's managed-runtime start-up — the wrapped
Android `Application` driving `com.pairip.VMRunner` on a real ART — never runs under the core.** No licence or
integrity result was faked, skipped or patched; where the only way forward would have required that, S-12 stopped
(see "Where this stops", below).

All work was in scratch. Scratch paths are shortened to `<scratch>`. Game files come only from bmac's own download
with Nasir's account and stay on disk, outside the repo.

## The scratch build and instrumentation

The client is S-10's `up-fix` source tree (upstream `mcpelauncher-manifest` `ng`, submodules at core `5ef097d`,
libc-shim `72cb73d`, client `61d957e`, plus the one-line linker page-rounding fix), rebuilt with S-12 logging
compiled behind the environment flag `S12_DL_LOG` so the instrumented binary stays usable without it. The logging,
in prose (no code is carried into the repo or bmac-core):

- In the Android linker's `dlsym`/`dlopen` boundary (`mcpelauncher-linker/bionic/linker/dlfcn.cpp`): one line per
  explicit `dlopen`/`dlsym`, with the name, the caller's return address, and the result (or `FAIL`). This boundary
  is hit only by explicit `dlopen`/`dlsym` calls, not by ordinary relocations, so a protected library's own calls
  stand out.
- In libc-shim: a line whenever `getauxval`, `__system_property_get`/`_find`, or the variadic `syscall` shim is
  called, with the argument.
- In the core's fault handler (`crash_handler.cpp`): the signal, faulting PC, the instruction word, `x8` and `x0`.

The same build also carries the one genuine provision S-12 added (see below): `getauxval(AT_HWCAP/AT_HWCAP2)`
returns real CPU feature bits instead of zero.

An lldb script broke on the linker's `mcpelauncher_linker_notifylldb(path, base)` to learn each library's load
base, set a breakpoint on `libpairipcore.so`'s `ExecuteProgram` (`base + 0x69ea8`), and logged its argument (the
per-library program name), its return, and PairIP's internal gate globals.

## What PairIP runs, and what the core answers

`libmaesdk.so` and `libPlayFabMultiplayer.so` each have a `DT_INIT` stub in a small, separate executable segment
placed after their data (file offset `0x6b8000`, vaddr `0x6c4000` for `libmaesdk.so`) — the segment the linker
page-rounding fix makes executable. The stub calls `libpairipcore.so`'s exported `ExecuteProgram(programName, …)`
with a per-library encrypted program, named with a random string that matches an opaque file the game ships under
`assets/`:

| Library | `DT_INIT` caller | Program name | `ExecuteProgram` return | Undeclared PLT slots |
|---|---|---|---|---|
| `libmaesdk.so` | `+0x6c4038` | `KUph1h6JA8kYel0O` | a context pointer | **188** (6195 of 6383 `.got.plt` slots carry a `R_AARCH64_JUMP_SLOT`; 188 do not) |
| `libPlayFabMultiplayer.so` | `+0x424038` | `8d8hiyT70b5uhOSL` | `0x9f` | **134** (S-10) |

Around that call, PairIP probes the environment. What it asks for, and what the core answered (S12 log):

- `getauxval(AT_HWCAP)` (0x10) — asked ~18 times; `getauxval(AT_HWCAP2)` (0x1a) — ~8 times. The stock core
  answers **0** for both.
- `__system_property_get("ro.arch")` — asked repeatedly; the core answers **empty**.
- During the fixup itself there were **no** `dlopen`/`dlsym` calls from `libpairipcore.so` or the protected
  library, **no** failed `dlsym` (0 of 579 across the whole load), and **no** unhandled `syscall`. PairIP writes
  the GOT from its own decrypted VM context, not through the dynamic linker. So the 188 unfilled slots are **not**
  a missing libc-shim symbol.

`ExecuteProgram` returns, and then the first call through an unfixed slot faults:

- `libmaesdk.so`: a constructor at `+0x67b81c` (`mov w0, #0x10; bl <plt stub +0x699710>`) jumps through
  `.got.plt` slot `+0x6b4880`, which still holds its file value `0x6808a0` — `libmaesdk.so`'s own `.plt` base,
  never relocated — so PC becomes `0x6808a0` and `EXC_BAD_ACCESS (code=1, address=0x6808a0)`.
- `libPlayFabMultiplayer.so`: the identical pattern, faulting at `0x404910` (its `.plt` base) with the return
  address at `+0x3ff958` — byte-for-byte the signature S-10 recorded.

On the stock core this does not exit: the fault handler's 1.26.70 pattern matcher spuriously matches the
unfixed-slot fault, zeroes 64 bytes and returns, and the fault repeats, so the process spins at 100% CPU with an
empty window. That is the "hang in `libmaesdk.so`" of S-10/S-11, now explained precisely.

## What S-12 provided, as Android would, and what happened

Two provisions were tried, both faithful to what a real device gives PairIP — neither alters PairIP's own logic:

1. **Real CPU feature bits for `getauxval`.** An Android arm64 device returns the kernel's HWCAP bitmap, not
   zero. The scratch build now returns the Linux-ABI `AT_HWCAP`/`AT_HWCAP2` bits for the features this host's CPU
   genuinely has (`0x3fb3f7fb` / `0x000a6181`), chosen so no advertised feature can fault with SIGILL (the risky
   bits — CPUID register access, SVE, SM3/SM4, pointer-auth — are left off; every other bit is backed by
   `sysctl hw.optional.arm.*`). `ro.arch` is left empty, which is what Android arm64 actually reports, so it was
   not changed. **Outcome: no change.** `libmaesdk.so` still faults at `0x6808a0`.

2. **A running `libpairipcore` with its `JNI_OnLoad`, and the `com.pairip.VMRunner` native registered.** On
   Android, `System.loadLibrary("pairipcore")` runs `libpairipcore`'s `JNI_OnLoad`, which sets up the PairIP VM.
   The stock core only `dlopen`s `libpairipcore` (to detect protection and wire SQLite); it never calls
   `JNI_OnLoad`. Upstream's compatibility mod has a "PairIP bridge" that does exactly this — registers
   `com.pairip.VMRunner.invoke` through jnivm and calls `libpairipcore`'s `JNI_OnLoad` — but it is compiled out in
   the `STANDALONE` build S-11 used. Rebuilding the mod with the bridge **on** (validation still off) and running
   it before the game libraries did initialise PairIP: `ExecuteProgram`'s gate globals, which are null without it,
   became set —

   | PairIP global | without bridge | with bridge |
   |---|---|---|
   | `libpairipcore + 0x98000` | null → prologue bails | `0x8` (non-null) |
   | `+ 0x98eb0` (flag) | — | `1` |
   | `+ 0x990a0`, `+ 0x990a8` (context pointers) | — | non-null |

   With the bridge, `libmaesdk.so`'s `ExecuteProgram` passes every prologue gate and enters its work path — and
   **still** returns without fixing the 188 slots, and still faults at `0x6808a0`. So the gate globals are
   necessary but not sufficient.

## Why it still withholds the fixups

The evidence points to one explanation. PairIP's per-library program reads its relocation data out of a VM context
that `JNI_OnLoad` and the app's start-up build from the Android managed runtime (the `AssetManager`/`ClassLoader`
path that reads the encrypted programs, and the `com.pairip.VMRunner` start-up chain the wrapped `Application`
invokes before any game library loads). Under the core there is no ART and no DEX: jnivm answers PairIP's JNI
queries with empty stand-ins, nothing invokes the app-level `VMRunner` start-up, and the core loads
`libminecraftpe.so` (which pulls `libmaesdk.so` and runs its `DT_INIT`) with no `Application` start-up ever having
run. The context pointers exist but describe nothing, so the program applies no fixups. This is consistent with
every observation: the globals are set yet the work path produces nothing; no external resolution is attempted;
the slots keep their pristine file value. It was **not** positively proved by making the fixups happen — doing so
would require the managed runtime described next.

## Where this stops (spike rule)

Two routes remain, and both are out of bounds for this spike:

- **Emulate enough of Android's managed runtime** (ART/Dalvik, the DEX, `AssetManager`, and the `com.pairip`
  start-up chain) for PairIP to build a real VM context and apply the fixups as designed. This is a large effort
  well beyond the launcher core, and it runs headlong into PairIP's device- and APK-integrity checks, which a
  non-Android host cannot pass without defeating them — i.e. it ends at the same wall.
- **Write the 188 / 134 relocations ourselves.** That is doing the protection's job and overriding the decision it
  makes by withholding them. The spike rules forbid faking, skipping or altering a protection's result, so this
  was not attempted.

Per the spike rule ("if the only way forward would be that, stop and report"), S-12 stops here.

## Confirmation runs

Every run used the S-12 instrumented `up-fix` client, fresh per-run data/cache and `XDG_*`, 1280x720, from `$HOME`.
Game directories were composed with symlinks so a chosen library could be the game's own while the rest stayed as
S-11's working c4 set (own `libminecraftpe.so`; Microsoft's public PlayFab 1.9.5 preloaded by the mod unless the
run was testing own PlayFab; `libmaesdk.so` either own or 1.26.0.2's).

| Run | Target under test | Provisions | Outcome |
|---|---|---|---|
| own-mae | own `libmaesdk.so` | stock (HWCAP 0), no bridge | `ExecuteProgram` returns; fault at `0x6808a0`; 100% CPU hang |
| own-mae + HWCAP | own `libmaesdk.so` | real `AT_HWCAP`/`AT_HWCAP2` | no change; same fault |
| own-mae + bridge | own `libmaesdk.so` | HWCAP + PairIP `JNI_OnLoad` bridge | gate globals set, work path entered; still no fixup; same fault |
| own-pf | own `libPlayFabMultiplayer.so` (1.26.0.2 `libmaesdk.so` so it is not the blocker) | HWCAP + bridge | `ExecuteProgram('8d8hiyT70b5uhOSL')` returns `0x9f`; fault at `0x404910`, return `+0x3ff958` |

## Not reached

- The game's own `libmaesdk.so` or `libPlayFabMultiplayer.so` loading; therefore no `OpenGL ES 3.1` line and no
  loaded world with the own libraries. S-11's substitute route (older `libmaesdk.so` + public PlayFab) remains the
  only way to the start screen, and its world-start gap (ADR-011) stands.
- Any attempt at PairIP's managed-runtime start-up or at the integrity gate, for the reasons above.
