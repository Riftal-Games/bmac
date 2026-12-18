# The local world join on 1.26.71.1 (S-14)

Findings behind [ADR-014](../decisions/ADR-014-local-world-join.md). Everything was done in scratch on an arm64
Mac, with upstream's client plus S-13's three scratch fixes, the game folder S-11 composed, and the compatibility
mod with Microsoft's public PlayFab library. Addresses are offsets in 1.26.71.1's `libminecraftpe.so` (arm64).
Decompiled code and strings were treated as data.

## Method

- **Decompiler.** Ghidra headless, the library imported without auto-analysis and functions decompiled on demand.
  Function bounds came from the exception-frame table; references were found by scanning for address-forming
  instruction pairs, calls and relocations. Calls that go through the library's single-instruction branch thunks
  have to be resolved to their targets before they can be named.
- **Live tracing.** An lldb script with breakpoints that log and continue. Two forms were used: attached after
  start, and launching the client so that start-up is covered. The library's base comes from the linker's own
  debugger hook.
- **Client logging.** Environment-gated lines in the client's HTTP stub (URL, method, curl result, status) and in
  libc-shim's socket calls.

Tracer notes worth keeping:

- The protected code faults on purpose and the client's handler repairs it. Under a debugger those faults must be
  passed through, or the game stops at the first one.
- A breakpoint on a function that runs every frame slows the game enough to change behaviour. Break on call sites
  or use one-shot breakpoints.
- Twice the client died with a bus error a few seconds into a launch-time trace. Untraced runs did not.

## The path from "Play Minecraft" to the join

| Step | Where | What it does |
|---|---|---|
| Server start finishes | `MinecraftGame::completeServerStartup`, `0x90117e4` | Builds the list of loading steps and pushes the "local world load" progress screen |
| First loading step | constructor `0x8d1aa78`; start `0x8d1add8`; tick `0x8d1ae14` | Holds the join callback. Its tick raises Timeout (reason 32) when 90 seconds pass without it becoming ready |
| Join callback | `0x90a45dc` | Builds 127.0.0.1 and the port, calls `joinMultiplayerWithAddress` (`0x9020824`) |
| Transport choice | probe `0xc39f308`, `TransportProber` | Tries the candidates, then continues into the NetherNet or RakNet join |
| Progress screen tick | `0x9d16ca4` | Starts the steps, only when the gate below allows it |
| Gate | `0x9a720a0` | True while the client's user reports a sign-in in progress |
| User check | `Social::UserImpl`, `0xa86949c` | True if any identity reports "signing in", or a sign-in is pending |

## What the traces showed

Runs a1 to a3 (attached after start, world created by the main session):

- `completeServerStartup` ran one second after the level opened, with a success result, and took the start path.
- The first loading step was constructed. Its start function was never called. Its tick was called from the
  progress screen, and exactly 90 seconds later the timeout was raised.
- The join callback, `joinMultiplayerWithAddress`, the probe and NetherNet's host set-up were never reached.
- In the live process the user had five identities. One reported "signing in": the PlayFab identity. A pending
  sign-in was also set.

Runs b1 to b6 (traced from launch, no clicks):

- At start-up the PlayFab identity moves to "signing in" and sends the title public key request. The client's HTTP
  stub logs status 200 for it. The function that parses the answer never runs.
- The game's HTTP layer queues the request and hands it to libHttpClient. Three requests were handed over in the
  first seconds (service discovery, the title key, the catalogue). The layer's completion function ran for none.
- The symbol log shows where the response entry point was bound: an address inside the preloaded PlayFab library,
  at exactly that library's export of the name. The lookup was made on the game library's handle.

Library facts, read from the files:

| Release | Separate libHttpClient | Entry points exported by the game library | Exported by its own PlayFab library |
|---|---|---|---|
| 1.21.72.01 | no | yes | ships none |
| 1.26.0.2 | yes | no | no |
| 1.26.71.1 | yes | no | yes |

The public PlayFab library the mod preloads exports them too. In both 1.26 releases the game lists PlayFab before
libHttpClient among its dependencies.

## The fix, and what followed

The scratch client resolves the HTTP classes' entry points in the game's libHttpClient first.

- Run c1 (traced from launch): completions arrive; the title key is parsed; the anonymous custom-ID login, the
  entity token and the user data requests follow; the PlayFab identity reaches "signed in" three seconds after it
  started. The run then died with the tracer's bus error.
- Run d1 (no tracer): the entry point is bound through libHttpClient's own handle. In the first minute 235 requests
  were made and all returned 200 or 202. The main session created a survival world: the level opened, the player
  connected one second later and spawned six seconds after that. The start screen no longer showed the Microsoft
  sign-in line. The client was left running.

## What the game contacts at start-up once HTTP works

Seen in run d1's first minute, by host: PlayFab (title API and catalogue content), Mojang's discovery,
authorization, entitlements, store, layout, messaging, persona, gatherings and signalling services, Xbox Live's
device authentication and title endpoints, Xbox asset hosts, and Microsoft's telemetry collector. A signalling
websocket is opened as well. No account is involved: the PlayFab login uses a device-generated ID and creates an
anonymous player record.

## Corrections to the S-13 notes

- "No service is contacted" was wrong. Requests were sent through the host's curl, which the socket log in
  libc-shim cannot see; their answers were lost to the binding defect.
- The fault the core repairs at start-up is on the main thread, in a function that reads like a scoped profiling
  timer walking a tree of static nodes. Nothing on the join path touches it. The reading of the function is an
  inference from its decompiled shape.
- The 90-second timeout is the loading step's own limit, not a network timeout.

## Other defects seen

Not fixed, not needed for the world to load, listed for later tasks:

- Several `MainActivity` and `HardwareInformation` methods are still unimplemented and answer zero or null
  (text-to-speech, time from process start, secure storage key, device details).
- The XAL key store call that saves the device key pair is unimplemented. The likely effect, not checked, is a
  new device identity on each launch.
- The telemetry SDK still cannot open its database (S-13).

## Not done

- No release was downloaded and no version was added to bmac's folder.
- 1.26.0.2 was not run; the bisect was not needed.
- Nothing was changed in bmac-core. The scratch client carries the four fixes plus logging.
