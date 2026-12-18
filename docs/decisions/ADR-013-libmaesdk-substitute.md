# ADR-013: The libmaesdk substitute, and what really stops 1.26.71.1 before a world

Status: proposed (partial result; the question changed; decisions for Nasir below)
Date: 2026-12-18
Spike: S-13 (docs/tasks/S-13-libmaesdk-substitute.md), following ADR-011 / S-11 and ADR-012 / S-12

## Context

ADR-011 left 1.26.71.1 at its start screen: "Play Minecraft" raised a generic error, and the borrowed 1.26.0.2
`libmaesdk.so` was named the likely cause. ADR-012 showed the game's own copy cannot load within the rules. S-13 was
to explain the failure from evidence and find the release whose `libmaesdk.so` carries 1.26.71.1 to a loaded world.

The evidence answered a different question. Traces and runs are in
[docs/upstream/libmaesdk-substitute.md](../upstream/libmaesdk-substitute.md). In short:

- **The failure is not `libmaesdk.so`.** The telemetry SDK's database error is a path the client does not redirect
  (`/data/local/tmp`), the game uses 26 of the library's symbols, and nothing in any trace touches it.
- **Three gaps on our side were found**, each in a different part of the core:

| | Part | Gap | Fixed in scratch | Result |
|---|---|---|---|---|
| 1 | mcpelauncher-client | `MainActivity.getTotalSpace(String)` is not implemented, so the game is told the disk has 0 bytes | Yes | Confirmed: the world is written and its level opens |
| 2 | mcpelauncher-core | The interface-lookup replacement is applied by name (`rtc::getifaddrs`); 1.26.71.1 renamed it `webrtc::getifaddrs` | Yes | Confirmed at start-up: interfaces are listed again. Not enough alone |
| 3 | libc-shim | On macOS a monotonic condition variable is created with the wall clock, so every bounded wait returns at once | Yes | Confirmed at thread level: the spinning thread sleeps, idle CPU roughly halves. No visible change to the join |

- **A fourth problem is open.** After the level opens, the game times out joining its own world over NetherNet
  ("Connection timed out", `InitialConnection-32`, which is the game's generic timeout). With all three fixes, the
  world's server thread runs, no thread is stuck, and neither WebRTC nor NetherNet's own log shows any attempt to
  connect: the joining side never asks. No socket is opened and no service is contacted. What it waits for is
  unknown.
- **No candidate release was checked or downloaded.** Nothing pointed at the library, so the 22 releases between
  1.26.0.2 and 1.26.71.1 were listed and left alone. No version was added to bmac's folder.

No licence or integrity result was faked, skipped or patched. Everything is in scratch; nothing is committed to
bmac-core.

## Options

| | Route | What it takes | Risks and open points |
|---|---|---|---|
| A | Land the three fixes; spike the join next | Three small core tasks, then one spike on the NetherNet join with the steps in the upstream doc | The join may turn out to be the protection (the encrypted data the core's fault repair zeroes), which would end this route for 1.26.7x |
| B | Find the newest release that loads a world, then walk forward | Download 1.26.0.2-era and later releases one at a time, with the three fixes, until the local join first fails | About 1 GB per release. Tells us which release changed the join, and gives a playable 1.26 version meanwhile. Not "the latest" |
| C | Keep hunting for another `libmaesdk.so` | The candidate check S-13 was asked for | No evidence it would change anything. Not recommended |
| D | Wait for upstream | Track issues 2007 and 2170 | Upstream has no NetherNet handling at all today, and its interface replacement is broken by the same rename |

## Decision

Recommended, for Nasir to confirm or change:

1. **The chosen `libmaesdk.so` source for 1.26.71.1 stays 1.26.0.2.** It loads, its imports are all declared, and
   the game runs through world creation and level open with it. Do not download other releases for this.
2. **Picking it automatically:** for an installed release whose own `libmaesdk.so` leaves imports undeclared, use
   the newest installed or downloadable release whose copy declares every jump-slot import and exports the symbols
   the game's `libminecraftpe.so` imports from it. That is a file check on two libraries, no launch needed. Today
   the only release known to pass is 1.26.0.2; 1.26.33.1 and later are reported not to (issue 2007). The check
   itself is untested beyond 1.26.0.2.
3. **Option A.** Land gaps 1 to 3 in bmac-core on normal core tasks; each is small, each is a real defect whatever
   happens to the join, and gap 3 affects every game version on macOS. Then one spike on the join.
4. **Option B inside that spike**, as its bisect step. The thread stacks and the NetherNet log trace are done and
   did not explain the wait.
5. **A decompiler for the join spike is Nasir's call.** The reverse-engineering tools on this machine have none
   configured, and adding one is a download. Without it the join spike works from strings and disassembly.
6. **Do not advertise 1.26.71.1 as runnable.** `compat.rs` and the version list stay as ADR-010 says.

ADR-011's claim that the world-start gap is a `libmaesdk.so` compatibility problem is withdrawn. Its other findings,
and ADR-010 and ADR-012, stand.

## What breaks per release

- **Java methods the game calls.** Each release can call a `MainActivity` method the client lacks; jnivm then
  answers zero or null without a visible error. `getTotalSpace` is this release's. Recheck with jnivm's trace.
- **Names the core hooks.** The core replaces game functions by mangled name. A namespace rename
  (`rtc` to `webrtc`) silently drops the replacement. Recheck every hooked name against the release's exports;
  the `--webrtc-debug` switch has the same problem.
- **The substitute libraries**, as ADR-011: the PlayFab export set and the `libmaesdk.so` import set.
- **The linker fix and the protected set**, as ADR-010 and ADR-012.

## Disk cost

| Item | Size |
|---|---|
| 1.26.71.1 | 1065.0 MB download, 1.2 GB on disk |
| 1.26.0.2, kept only for its `libmaesdk.so` | 933.6 MB download |
| Each further release, if option B is taken | about 1 GB |

Only `libmaesdk.so` is needed from the older release. bmac downloads whole versions today, so the substitute costs
a second full version on disk unless the download learns to fetch one library.

## Consequences

Easy:

- The world-create failure is explained and fixed with one small method.
- Two defects that affect more than this release are now known: the hook rename, and the condition-variable clock
  on macOS.
- No second game version beyond 1.26.0.2 is needed for the substitute.

Hard:

- 1.26.71.1 still has no loaded world, and the remaining blocker is not understood.
- S-11's diagnosis was a guess that cost a spike. Failures in this core show up far from their cause, and only the
  call traces found them.
- Every release needs its Java calls and hooked names rechecked, on top of ADR-011's library checks.

Follow-up work, task-sized. None is started.

1. **mcpelauncher-client: `getTotalSpace`.** Add the method beside `getUsableSpace`, returning a real or constant
   size not smaller than the usable one. Record in docs/upstream/patches.md. Check 1.21.72.01 still starts.
2. **mcpelauncher-core: hook both namespaces.** Add `webrtc::getifaddrs` and `webrtc::freeifaddrs` beside the
   `rtc` names, and the same for the `--webrtc-debug` lookups in the client. Record in patches.md.
3. **libc-shim: condition-variable clock on macOS.** Remember each condition variable's clock and wait relative to
   it; give `pthread_condattr_init` Android's default clock. Record in patches.md. Check 1.21.72.01 still plays.
4. **Spike: the local NetherNet join on 1.26.71.1**, with the steps under "What to try next" in the upstream doc,
   option B as its bisect step.
5. **mcpelauncher-client: redirect `/data/local/tmp`** into the data folder, so the telemetry SDK's database opens.
6. **libc-shim: the smaller network defects** listed in the upstream doc (`sendmsg` address, `recvmsg` pointer, the
   short interface entry, IPv6 discovery).
7. **A per-release check script** for item 2 of the decision and the two rechecks under "What breaks per release":
   undeclared imports, hooked names present, Java methods called but missing.

Still to check: what the join waits for; which check refuses to save on a 0-byte disk; whether the data the core's
fault repair zeroes matters after start-up; 1.21.72.01 with the three fixes.
