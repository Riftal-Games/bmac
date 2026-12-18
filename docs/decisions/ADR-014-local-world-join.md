# ADR-014: Why 1.26.71.1 timed out joining its own world, and the fix

Status: proposed (result reached in scratch; decisions for Nasir below)
Date: 2026-12-18
Spike: S-14 (docs/tasks/S-14-local-world-join.md), following ADR-013 / S-13

## Context

ADR-013 left 1.26.71.1 creating a world, opening its level, and then showing "Connection timed out". The joining
side never asked NetherNet to connect, and what it waited for was unknown.

S-14 read the path in a decompiler, traced it in a live client, and found the cause on our side. With one more
scratch fix, **1.26.71.1 loads a world**: survival HUD, terrain, the first tutorial toast, about 30 seconds after
"Play Minecraft". The evidence is in [docs/upstream/local-world-join.md](../upstream/local-world-join.md).

### The cause

The client binds the Java HTTP classes' native entry points (the `Java_com_xbox_httpclient_*` names) to the wrong
library.

- From 1.26 the game ships libHttpClient as its own library, `libHttpClient.Android.so`. It owns the Java HTTP
  classes the client implements, and it defines those entry points.
- The PlayFab library also carries a copy of libHttpClient and exports the same entry-point names. That is true of
  1.26.71.1's own `libPlayFabMultiplayer.so` and of Microsoft's public PlayFab release that the compatibility mod
  preloads in its place.
- The client looks the names up on the game library's handle. That lookup walks the game's dependencies in the
  order they are listed, and PlayFab is listed before libHttpClient. The PlayFab copy wins.
- So every HTTP response the client hands back goes to a copy of libHttpClient that never made the request. The
  request's owner is never told it finished. No error is shown and nothing is logged.

### How that becomes a timeout

1. No request made through the game's HTTP layer ever completes: service discovery, the store catalogue, and the
   first call of the game's own PlayFab sign-in.
2. That PlayFab sign-in is the game's anonymous device login. It moves to "signing in", sends its first request,
   and stays there.
3. While any identity of the user is signing in, the progress screen does not start its loading steps.
4. The first loading step of a local world holds the callback that joins 127.0.0.1. It is never started, so it
   never asks NetherNet for anything, and after its own 90-second limit it raises the generic timeout.

This is not the protection. No licence or integrity result is involved, and none was faked, skipped or patched.

### The fix

Resolve the `Java_com_xbox_httpclient_*` entry points in the game's `libHttpClient.Android.so` first, when the game
ships that library, and fall back to the existing lookup otherwise. One small change in mcpelauncher-client, where
the natives are registered.

With it, in the first seconds after start: requests complete, the PlayFab identity goes from signing in to signed
in, and the start screen no longer shows "Signing in with your Microsoft account…".

### What changes for the user

With HTTP working, the game does by itself what it does on a device at start-up:

- an anonymous PlayFab login with a device-generated ID, which creates an anonymous PlayFab player record for that
  data folder;
- an Xbox device token request;
- calls to Mojang's discovery, authorization, entitlement, store, messaging and content hosts, and a signalling
  websocket.

No account is signed in and nothing is typed. Before the fix the first of these requests were already sent and their
answers were lost; the game now acts on the answers and goes on to the rest. ADR-013's line "no service is contacted" was
wrong: its socket log could not see requests the client sends through the host's curl.

## Options

| | Route | What it takes | Risks and open points |
|---|---|---|---|
| A | Land the four fixes in bmac-core, then make 1.26.71.1 a supported launch | Four small core tasks (below), then a launcher task for the composed game folder and the mod | The run still depends on the compatibility mod, the public PlayFab library and the 1.26.0.2 `libmaesdk.so` (ADR-011, ADR-013) |
| B | Land only the binding fix now | One core task | The other three are still needed to reach the world; nothing is gained by splitting |
| C | Offer the fix upstream as well | An issue or pull request on mcpelauncher-client | Upstream may solve it differently; our patch stays small either way |

## Decision

Recommended, for Nasir to confirm or change:

1. **Option A.** Land these four in bmac-core, one concern per commit, each recorded in docs/upstream/patches.md:

| | Part | Change | Found in |
|---|---|---|---|
| 1 | mcpelauncher-client | Implement `MainActivity.getTotalSpace(String)` so the game is not told the disk has 0 bytes | S-13 |
| 2 | mcpelauncher-core | Apply the interface-lookup replacement under the `webrtc::` name as well as `rtc::` | S-13 |
| 3 | libc-shim | On macOS, give a monotonic condition variable a monotonic clock, so bounded waits wait | S-13 |
| 4 | mcpelauncher-client | Resolve the `Java_com_xbox_httpclient_*` entry points in `libHttpClient.Android.so` first when the game ships it | S-14 |

2. **Option C** after the core task lands, if Nasir wants it. It is a public post, so it is his call.
3. **Say in the launcher's notes what the game contacts at start-up** (the list above). It is the game's own
   behaviour, but it is new compared with what our earlier builds let it do.

## Other 1.26 releases

- The defect needs two things: a separate `libHttpClient.Android.so`, and a PlayFab library that exports the same
  entry points and is listed first. 1.26.71.1 has both with its own files.
- 1.26.0.2 ships the separate library, and its own PlayFab library does not export the entry points. Run with the
  public PlayFab library preloaded, as the mod does, it would still be affected, because that library exports them.
  Not run.
- 1.21.72.01 defines the entry points in the game library itself and ships no PlayFab library. Not affected; the
  fix falls back to today's lookup.
- The fix does not depend on the release: it prefers the library that owns the Java classes whenever that library
  exists.

## Untested

- Only one world was created and entered, once, on the scratch build. No play session, no second launch of the
  same data folder, no multiplayer.
- The four fixes were only run together. Whether the world loads with the binding fix but without one of the
  other three was not tried.
- 1.26.0.2 and the releases between it and 1.26.71.1 were not run. No release was downloaded.
- How a real device chooses between the two copies of the entry points was not established.
- The client still depends on the borrowed `libmaesdk.so` and the preloaded PlayFab library; neither was changed.
- A launch-time tracer made the client die with a bus error twice. The untraced run did not, so this is taken for
  a side effect of the tracer, not shown.

## Consequences

- The latest release reaches a loaded world on macOS with four small patches on our side and no change to any
  protected file.
- The gate in step 3 is general: any identity stuck in "signing in" blocks every loading screen. A later release
  that adds an identity our client cannot answer would show the same timeout, and the same tracing finds it.
- ADR-013's option B (bisecting releases) is not needed.
