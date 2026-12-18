# ADR-012: Loading the latest release's own PairIP-protected libraries

Status: proposed (negative result; decision for Nasir below)
Date: 2026-12-18
Spike: S-12 (docs/tasks/S-12-own-libmaesdk.md), following ADR-011 / S-11

## Context

S-11 reached 1.26.71.1's start screen, but only by swapping in another release's `libmaesdk.so` and Microsoft's
public PlayFab for the game's own PairIP-wrapped copies; creating a world then fails. S-12 was to make the game's
**own** `libmaesdk.so` (and, if possible, its own `libPlayFabMultiplayer.so`) load the way an Android device loads
them — by providing what Google Play's PairIP protection asks the system for, never by faking, skipping or altering
what the protection decides — and reach a loaded world.

It could not be done within those rules. The full trace is in
[docs/upstream/own-protected-libraries.md](../upstream/own-protected-libraries.md). In short:

- Each protected library's `DT_INIT` calls `libpairipcore.so`'s `ExecuteProgram` with a per-library encrypted
  program. Under the core it **runs and returns**, but **withholds the protected import fixups** — 188 `.got.plt`
  slots in `libmaesdk.so` (6195 of 6383 carry a relocation; 188 do not), 134 in `libPlayFabMultiplayer.so`. The
  first call through an unfixed slot jumps to the library's own `.plt` base (`0x6808a0` for `libmaesdk.so`,
  `0x404910` for PlayFab, matching S-10), faults, and the core's 1.26.70 fault-handler pattern spuriously matches
  and loops at 100% CPU. This is the S-10/S-11 "hang", now pinned down.
- While loading, PairIP probes `getauxval(AT_HWCAP/AT_HWCAP2)` (the core answered 0) and
  `__system_property_get("ro.arch")` (empty — which is also what Android arm64 returns). It issues **no**
  `dlopen`/`dlsym` and **no** `syscall` during the fixup, and no `dlsym` ever fails: PairIP writes the GOT from its
  own decrypted VM context, not through the dynamic linker, so the gap is not a missing libc-shim symbol.
- S-12 then provided, faithfully: real `AT_HWCAP`/`AT_HWCAP2` CPU-feature bits (as a device gives), and — via
  upstream's compatibility-mod "PairIP bridge", rebuilt with the bridge on — a running `libpairipcore` whose
  `JNI_OnLoad` ran and whose `com.pairip.VMRunner` native was registered. The bridge set PairIP's gate globals
  (`+0x98000`, `+0x98eb0`, `+0x990a0`, `+0x990a8`), so `ExecuteProgram` passed every prologue gate and entered its
  work path. It **still** applied no fixups and still faulted.

The remaining missing piece is PairIP's managed-runtime start-up: on Android the wrapped `Application` drives
`com.pairip.VMRunner` on a real ART, reading the encrypted programs through `AssetManager`/`ClassLoader`, before
any game library loads. Under the core there is no ART, no DEX, and nothing invokes that start-up, so PairIP's VM
context describes nothing and the program applies no fixups. Providing that faithfully would mean emulating
Android's managed runtime — a large effort beyond the launcher core — and it would then meet PairIP's device- and
APK-integrity checks, which a non-Android host cannot pass without defeating them. The only other route, writing
the 188 / 134 relocations ourselves, is doing the protection's job and overriding its decision. Both are out of
bounds, so S-12 stopped (spike rule).

## Core changes, as task-sized items

Everything below is in scratch; nothing was committed to bmac-core (spike rule). Items 1–2 are the faithful
provisions S-12 found; they are correct and worth landing, but they do **not** reach a loaded world on their own.

1. **`getauxval(AT_HWCAP/AT_HWCAP2)` should return real CPU feature bits** (libc-shim), not zero. A device gives
   PairIP the kernel HWCAP bitmap; zero reads as "not a device". Return the Linux-ABI bits for the features this
   host's CPU genuinely has (backed by `sysctl hw.optional.arm.*`), leaving off anything that could fault with
   SIGILL (CPUID-register access, SVE, SM3/SM4, pointer-auth). This is a general faithfulness fix, not specific to
   the game. **Recheck per release:** none; it is CPU-, not game-, dependent.
2. **The core should initialise `libpairipcore` the way `System.loadLibrary` does** — call its `JNI_OnLoad` with
   the core's `JavaVM` and register `com.pairip.VMRunner.invoke` through jnivm — before loading `libminecraftpe.so`.
   Today the core only `dlopen`s `libpairipcore`. This is what upstream's mod bridge does; folding it into the core
   (rather than depending on the mod) is the clean home. **Recheck per release:** the `com.pairip` class/method
   names and signatures, and that `JNI_OnLoad` still sets the gate globals.
3. **The blocker, not a task:** PairIP's managed-runtime start-up (ART/DEX + the `com.pairip` start-up chain) and
   its integrity gate. This is the reason the own libraries do not load. It is not a bounded core change; see
   Options.

## What to recheck per release

- The protected set and the undeclared-slot counts (`libpairipcore.so` wraps `libminecraftpe.so`, `libmaesdk.so`,
  `libPlayFabMultiplayer.so`; the counts move per release).
- The linker page-rounding fix stays load-bearing (the `DT_INIT` segment is non-executable without it).
- The `com.pairip` class/method names and `ExecuteProgram`'s export offset, if item 2 is pursued.

## Are the S-11 mod and substitute libraries still needed?

**Yes, both, for now.** Because the own libraries cannot be loaded within the rules, reaching the start screen
still needs S-11 route C: the compatibility mod (built from source, Google Play part off) to preload Microsoft's
public PlayFab (1.9.5+ for this release) and to compose an older release's `libmaesdk.so` (1.26.0.2) in place of
the own copy. S-12 changes none of that; it only explains why the own copies cannot replace the substitutes yet,
and that the world-start gap (ADR-011) is downstream of the `libmaesdk.so` version mismatch, not of the protection.

## Options

| | Route | What it takes | Risks and open points |
|---|---|---|---|
| A | Keep route C (substitutes); land items 1–2 anyway | Nothing new to reach the start screen; items 1–2 are small, correct, version-independent | Still no loaded world (ADR-011's `libmaesdk.so`-fit problem); per-release fragility stays |
| B | Emulate Android's managed runtime for PairIP | A real-enough ART/DEX + `AssetManager` + the `com.pairip` start-up chain so PairIP builds a true VM context and fixes the GOTs as designed | Very large, well beyond the core; and it then meets PairIP's device/APK integrity checks, which a non-Android host cannot pass without defeating them — ends at the same wall. Sharpest terms question (ADR-005). Not attempted |
| C | Write the protected relocations ourselves | Reconstruct and apply the 188 / 134 fixups | Doing the protection's job / overriding its decision. Forbidden by the spike rules. Not attempted |
| D | Wait for upstream | Track issues 2007 / 2170 and the mod's releases | No date; upstream's macOS arm64 range is still 1.19.70–1.21.73 |

## Decision

Recommended, for Nasir to confirm or change:

1. **Do not advertise 1.26.71.1 as runnable.** It renders with substitutes but has no loaded world; `compat.rs`
   and the version list stay as ADR-010/011 say.
2. **Option A.** Keep route C for the start screen, and land items 1 and 2 in bmac-core on a normal core task
   (not in this spike) because they are correct and version-independent: item 1 makes `getauxval` faithful; item 2
   initialises `libpairipcore` the way Android does and removes the dependency on the mod's bridge for that step.
   Neither reaches a loaded world.
3. **Hold options B and C.** B is the only route that could load the own libraries, and it is a managed-runtime
   emulation project that still ends at PairIP's integrity gate; C is forbidden. Neither is a launcher task. If the
   latest release must play to a loaded world, the realistic path remains S-11's substitute route plus finding a
   `libmaesdk.so` that both loads and fits (ADR-011), not loading the own copy.
4. **Route D stays closed**, unchanged from ADR-010/011.

S-12 kept strictly to the rules: it provided what PairIP probes (CPU features, a running `libpairipcore` with its
`JNI_OnLoad`) and never faked, skipped or altered a protection result. Where the only remaining step would require
that, it stopped.

## Consequences

Easy:

- The hang is fully explained: PairIP withholds the import fixups; the unfixed slot holds the `.plt` base; the
  fault-handler pattern loops. A launcher deadline (ADR-010 follow-up 3) is still the right way to turn this into a
  clean error for unsupported versions.
- Items 1–2 are small, safe and independent of the terms question.

Hard:

- The latest release's own protected libraries are out of reach of the launcher core. Reaching them needs an
  Android managed runtime the core does not have and an integrity gate a non-Android host cannot pass; the honest
  conclusion is that route C's substitutes remain necessary.
- "Support the latest release" therefore still means the per-release substitute hunt of ADR-011, with its
  world-start gap, not loading the game's own libraries.

ADR-009, ADR-010 and ADR-011 stand. ADR-011's open question — whether the own `libmaesdk.so` could replace the
substitute — is answered: not within these rules, and the reason is the protection's managed-runtime start-up, not
a missing system symbol.

## Follow-up work

Carries forward ADR-010 follow-ups 1, 2, 7 (linker fix and pins prepared; `compat.rs`/version list unchanged) and
ADR-011 items 5–8 (blocked on the terms decision). New, task-sized:

1. **libc-shim: faithful `getauxval` HWCAP/HWCAP2** (ADR-012 item 1). Small, CPU-derived, SIGILL-safe.
2. **core: initialise `libpairipcore` via `JNI_OnLoad` + register `com.pairip.VMRunner`** before loading
   `libminecraftpe.so` (ADR-012 item 2), folding in what the mod bridge does.
3. **Still open:** whether any managed-runtime emulation could clear PairIP's start-up and integrity gate on a
   non-Android host (option B) — a research question for ADR-005's terms decision, not a launcher task.
