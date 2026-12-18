# Why 1.26.71.1 does not reach a loaded world (it is not libmaesdk)

What stops the newest release between its start screen and a loaded world on bmac-core, found in spike S-13 on
2026-12-18 (Apple M2 Max, macOS 27.2.1). The decision is in
[ADR-013](../decisions/ADR-013-libmaesdk-substitute.md); the groundwork is
[latest-release-run.md](latest-release-run.md) (S-11) and [own-protected-libraries.md](own-protected-libraries.md)
(S-12).

Result in one line: **the "Play Minecraft" failure S-11 blamed on the borrowed `libmaesdk.so` is three gaps in the
client, the core and libc-shim; with two of them fixed in scratch the world is created and its level opens, and the
game then times out joining its own world over NetherNet. That last step is still open.** No other release's
`libmaesdk.so` was needed, so none was downloaded.

All work was in scratch. Scratch paths are shortened to `<scratch>`, a run's folder to `<run>`. Game files come only
from bmac's own download with Nasir's account. No licence or integrity result was faked, skipped or patched. Nothing
is committed to bmac-core.

## Setup

Every run used S-11's c4 set: the 1.26.71.1 game folder with `libmaesdk.so` taken from 1.26.0.2, the compatibility
mod built from source with its Google Play part off, Microsoft's public PlayFab 1.9.5, and the `up-fix` core
(upstream `ng` with core `5ef097d`, libc-shim `72cb73d`, client `61d957e`, plus the linker page-rounding fix). Fresh
data, cache and `XDG_*` folders per run, 1280x720, started directly.

The client was rebuilt with logging, each part behind an environment flag:

- every file path the game passes to libc, and the result of `mkdir`, `statvfs` and `realpath`;
- jnivm's own trace of every Java method the game looks up or calls (`JNIVM_ENABLE_TRACE`);
- the core's fault handler (S-12's logging);
- every `socket`, `bind`, `connect`, `sendto`, `sendmsg`, `recvfrom`, `recvmsg`, `getsockname`, `setsockopt` and
  `getifaddrs`, with addresses and results;
- WebRTC's own debug log, through the client's `--webrtc-debug` switch (pointed at the renamed symbols).

The build also carries S-12's real `getauxval` CPU bits, which S-12 showed changes nothing here. The main session
drove the window (Deskward); this spike read the logs.

## What S-11 got wrong

S-11 took the telemetry SDK's `Failed to open database file: (14)` as a sign that 1.26.0.2's `libmaesdk.so` does not
fit 1.26.71.1. The path log shows otherwise: the SDK opens `/data/local/tmp/1cc8ecb09142448998fee840a1269be8.db`.
The client redirects `/data/data` to the data folder and nothing else under `/data`, so on a Mac that path does not
exist and cannot be created. It is a missing redirect, not a version mismatch.

The game also uses very little of the library: `libminecraftpe.so` imports 26 symbols from `libmaesdk.so`, and all
resolve from the 1.26.0.2 copy. Nothing in any trace below touches it.

## Gap 1: `getTotalSpace` (client). The world is never saved

"Play Minecraft" on the first-run summary calls, in the oreui bundle, `addWorld`, `saveLocalWorld`, then
`startLocalWorld`. The summary shows its "Something went wrong / Please try again later. / Close" modal when the
save reports an error or the start result is `WorldNotInLevelList`, `WorldNotFoundInFileSystem` or
`GameServerStarterNotReady`.

Run e2, at the click:

- no `mkdir` under `minecraftWorlds/` at all, and the folder stayed empty;
- the game then looked for the world's pack lists, its folder, `SYNC_LOCK`, `copyInProgress.sentinel`, `level.dat`,
  `level.dat_old` and its icons, which is the start step looking for a world that was never written;
- no fault and no new Java call.

The Java trace shows the game calling `MainActivity.getTotalSpace(String)` every five seconds, next to
`getUsableSpace(String)`. The client implements the second (a constant 1 TiB) and not the first, so jnivm answers 0:
a disk of 0 bytes with 1 TiB free.

Run g1 added `getTotalSpace` to the scratch client (a constant 2 TiB). Same click: the world folder is created
(`mkdir` of the world, `resource_packs`, `behavior_packs`, `db`, all returning 0), `level.dat` and the LevelDB files
are written, and the log carries `Opening level '<run>/data/games/com.mojang/minecraftWorlds/<id>/db'` and
`Pack Stack - None`. The loading screen with tips and a progress bar appears.

The before/after pair is the evidence. Which check inside the game refuses to save on a 0-byte disk was not traced.

## Gap 2: `webrtc::getifaddrs` (core). The game cannot list network interfaces

After the load, g1 ended in "Connection timed out." (codeword Kelp; details `InitialConnection-32`,
`Transport: NetherNet:2259`, `NetworkType: 0`). 1.26.71.1 joins its own local world over NetherNet (WebRTC).
1.21.72.01 logged `Player connected` at the same point.

Run h1, at the start screen:

- LAN discovery works: one UDP socket on `[::]:7551`, a 64-byte broadcast to `255.255.255.255:7551` every two
  seconds, received back.
- `socket(AF_NETLINK, SOCK_RAW)` fails with errno 47, once per discovery round (19 in 40 s). An lldb backtrace puts
  the caller in `libminecraftpe.so` at `webrtc::getifaddrs`, under `BasicNetworkManager::CreateNetworks` and
  `UpdateNetworksOnce`.

The core already replaces the game's interface lookup with libc-shim's, because the game's version reads interfaces
from an Android netlink socket. It does so by name, `_ZN3rtc10getifaddrsEPP7ifaddrs` and
`_ZN3rtc11freeifaddrsEP7ifaddrs` (mcpelauncher-core `src/minecraft_utils.cpp`). 1.26.71.1 exports
`_ZN6webrtc10getifaddrsEPP7ifaddrs` and `_ZN6webrtc11freeifaddrsEP7ifaddrs` instead; 1.21.72.01 and 1.26.0.2 still
export the `rtc` names. So the replacement silently stopped applying.

Run i1 added the two `webrtc` names to the scratch core. At the start screen the shim's `getifaddrs` is now called,
the netlink failures are gone, and discovery goes out on each interface's broadcast address with replies from each.
The join still timed out.

## Gap 3: condition-variable clock (libc-shim). Timed waits return at once

A two-second sample of i1 showed the `NetherNet Signal` thread spinning: `pthread_cond_timedwait` returned
immediately, every time.

On macOS, libc-shim creates every condition variable with the default (wall-clock) clock: the line that copies the
clock from the Android attribute is compiled out for Apple (`src/pthreads.cpp`, `host_condattr`). WebRTC creates
its condition variables with the monotonic clock and passes monotonic deadlines. macOS reads those as wall-clock
times far in the past and answers "timed out" at once. `pthread_cond_timedwait_monotonic_np` is mapped to the same
call. So on macOS every bounded wait on a monotonic condition variable fails instantly, for every game version.

Run j1 changed the scratch shim to remember each condition variable's clock and, for monotonic ones, wait for the
remaining time with the relative-wait call macOS has. The `NetherNet Signal` thread then sleeps in the wait (629 of
630 samples), and the idle start screen's CPU use fell from about 115% to between 35% and 66%.

The join still timed out (run k1).

## The open blocker: the local NetherNet join

Run k1 had all three fixes and WebRTC's debug log on. Between `Opening level` and the timeout 91 s later:

- WebRTC logged nothing. Its one line in the whole run is from start-up (`network.cc`, an interface skipped for not
  running).
- The process opened no socket, made no connection, and sent nothing: not even the LAN discovery broadcast, which
  had gone out every two seconds until the world opened and did not resume.
- The Java trace shows only `Store.hasVerifiedLicense()`, the periodic disk-space pair, and housekeeping calls.

Run m4 added two things with lldb attached: a trace of NetherNet's own log calls, and a dump of every thread's
stack 5, 20, 45 and 80 s after `Opening level`.

- **NetherNet's log.** The library's components pass their messages to one shared log method; a breakpoint on it
  records the level, the caller and the message text (without its arguments). Before the click it shows only the
  LAN broadcast, every two seconds. At world open it shows three messages and then nothing until the timeout: a
  discovery request received, the game's own id removed from the set of broadcast ids, and the broadcast task
  stopped because no ids are left. There is no message about a session, a connection request, an offer, an answer,
  a candidate or a signalling delivery, from either the host or the joining side. This assumes every NetherNet
  component logs through that one method, which was not proven.
- **The stacks.** Nothing is stuck. In all four dumps the server thread is in its normal update loop, sleeping
  until the next tick; the four NetherNet threads are idle (`LAN` and `Network` in `epoll_wait`, `Signal` and
  `Worker` in condition waits); the worker pools wait for work. The main thread is in a mutex wait in every dump,
  but it is the same wait it spends most of each frame in at the start screen (609 of 630 samples in run j1), so
  it is frame pacing, not a deadlock.
- **The reason code.** The game's table of disconnect reasons puts `Timeout` at index 32, so
  `InitialConnection-32` is the generic timeout. The table also has about twenty NetherNet reasons (negotiation
  timeouts, signalling delivery failures, no signalling channel, not logged in). None of them fired.

So the world's server runs, and the joining side never asks NetherNet for a connection: the failure is before
signalling, candidates, DTLS or SCTP, and no online service is contacted. What the join waits for is still not
known.

What the binary says about signalling, from its strings and the code that uses them: NetherNet has a LAN path on
UDP 7551 (discovery, plus signalling delivery between ids found there), an HTTP signalling server and client, and
the online signalling service over JSON-RPC, which needs a sign-in. Which of these a local world uses could not be
read from the trace, because none of them was used.

A second client was running on the same Mac during m4 (Nasir's own try, which got the same timeout). Its
discovery packets are in m4's network log; the result matches k1, which ran alone.

### Tools

The REA reverse-engineering tools opened the library but had no decompiler behind them on this machine (Ghidra,
Hopper, IDA and Kuna all reported as not configured), and installing one is a download this spike's rules do not
allow. The findings above come from the library's string table, a scan for the code that references a given
string, `objdump` on short ranges, and lldb.

Upstream has nothing to compare with. The newest client, core, shim and the compatibility mod's source contain no
NetherNet handling: only the `rtc::getifaddrs` replacement that the rename defeats, and a `--webrtc-debug` switch
that looks up `rtc::LogMessage` names 1.26.71.1 no longer has. There is no setting that puts local worlds back on
RakNet.

### What to try next

1. With a decompiler configured for REA (Nasir's choice: it is a download), read the code path from
   `startLocalWorld` to the first NetherNet call on the joining side, and what it waits on. This is now the
   shortest route; the trace says where not to look.
2. Start 1.26.0.2 whole on this client with the three fixes and create a world. If it loads, walk the releases
   forward to the first one whose local join fails; that is also the first real use for the candidate list below.
3. Run the same NetherNet log trace from process start, not from the start screen, to see how the host and the
   signalling channels are set up, and whether anything is refused there.
4. Check the fault the core repairs at start-up (below): if the data it zeroes is something the join needs, the
   blocker is the protection, not the client, and this route ends for 1.26.7x.

## Other defects seen, not fixed

| Where | What | Effect seen |
|---|---|---|
| client | No redirect for `/data/local/tmp` | The telemetry SDK cannot open its database; harmless so far |
| libc-shim | `sendmsg` and `sendmmsg` pass an Android-layout destination address to macOS unconverted | Not hit in these runs |
| libc-shim | `recvmsg` leaves the caller's address pointer aimed at a local buffer | Not hit in these runs |
| libc-shim | The interface list entry is shorter than Android's (no broadcast address, no data field) | Unknown. The game has a second, un-namespaced `getifaddrs` of its own that still fails on netlink |
| libc-shim | Joining the IPv6 discovery group fails (errno 49), and the send to `ff02::1` fails (errno 65) | IPv4 discovery works |
| game | "Image failed to load from memory: unknown image type", twice a frame | New with 1.26.71.1 on this setup; cause unknown |
| core | The fault handler's 1.26.70 repair fires once at start-up, at `libminecraftpe.so` + `0x8e453b4` | The struct it zeroes sits in `.data` at offset `0x20f30`; its bytes look random and are the same in the file on disk. Upstream's comment calls this encrypted static data |

## Candidate releases

`bmac versions remote --all` lists 22 releases between 1.26.0.2 and 1.26.71.1. **None was checked or downloaded**:
the evidence above never pointed at `libmaesdk.so`, and each download is about 1 GB.

| Release | Version code | `libmaesdk.so` checked |
|---|---|---|
| 1.26.70.3 | 972607003 | no |
| 1.26.66.1 | 972606601 | no |
| 1.26.62.1 | 972606201 | no |
| 1.26.60.4 | 972606004 | no |
| 1.26.52.3 | 972605203 | no |
| 1.26.51.1 | 972605101 | no |
| 1.26.50.4 | 972605004 | no |
| 1.26.45.1 | 972604501 | no |
| 1.26.44.3 | 972604403 | no |
| 1.26.40.5 | 972604005 | no |
| 1.26.33.1 | 972603301 | no (issue 2007 puts withheld imports here already) |
| 1.26.32.2 | 972603202 | no |
| 1.26.31.1 | 972603101 | no |
| 1.26.30.5 | 972603005 | no |
| 1.26.21.1 | 972602101 | no |
| 1.26.20.4 | 972602004 | no |
| 1.26.13.1 | 972601301 | no |
| 1.26.12.2 | 972601202 | no |
| 1.26.10.4 | 972601004 | no |
| 1.26.3.1 | 972600301 | no |
| 1.26.2.1 | 972600201 | no |
| 1.26.1.1 | 972600101 | no |

1.26.0.2's copy (933.6 MB download, already on disk from S-11; sha256 in
[latest-release-run.md](latest-release-run.md)) stays the substitute.

## Runs

| Run | Change from the one before | Outcome |
|---|---|---|
| e2 | c4 set, logging only | "Play Minecraft": modal; no world folder written |
| g1 | `getTotalSpace` in the client | World written, level opens, loading screen; "Connection timed out" after about 90 s |
| h1 | network logging, not clicked | Netlink socket failing under `webrtc::getifaddrs` |
| i1 | `webrtc::` hook names in the core | Interfaces listed; same timeout |
| j1 | condition-variable clock in libc-shim, not clicked | `NetherNet Signal` thread no longer spins |
| k1 | WebRTC debug log on | Same timeout; WebRTC is never asked to connect |
| m4 | lldb attached: NetherNet log trace and thread stacks | Same timeout; NetherNet is never asked to connect; no thread stuck |

## Not reached

- A loaded world on 1.26.71.1.
- The exact check behind gap 1, and whether gap 3 changes anything the player sees beyond CPU use.
- Any release's `libmaesdk.so` other than 1.26.0.2's.
- 1.21.72.01 with the three fixes (they should not affect it; not launched).
