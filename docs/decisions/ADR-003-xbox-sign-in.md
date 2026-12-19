# ADR-003: How bmac handles Xbox (Microsoft account) sign-in

Status: proposed
Date: 2026-12-17
Spike: S-3

Source keys such as `[cli]` and `[wv]` name a repo at a fixed commit. The full list is in the "Sources" table
of `docs/upstream/xbox-sign-in.md`. The keys shared with S-2 (`man`, `cli`, `fu`, `mb`, `ui`, `uim`, `bmc`,
`bcli`) are at the same commits as in `docs/upstream/client-cli.md` and ADR-002.

| Key | Repo | Commit |
|---|---|---|
| cli | github.com/minecraft-linux/mcpelauncher-client | `78904982c13d7bcec7af4b572b18cac83d930d31` (pinned by `man` `fb58aa2d`) |
| wv | github.com/freundTech/mcpelauncher-webview | `cbd635c191184a9cec847dc67b473268a5222f30` (pinned by `man`) |
| bwv | github.com/freundTech/mcpelauncher-webview | `2241325232e96d17c9c8b5ac507b4ce7475d91f4` (pinned by `bmc` `ecc69c3c`) |
| msam | github.com/minecraft-linux/msa-manifest | `dc2c2d6edb72613239307760da084768dedf4908` |
| msad | github.com/minecraft-linux/msa-daemon | `d5922bad7d11b1ebba706de2a1f924a1f1a9676c` |
| msa | github.com/minecraft-linux/msa | `fb69b65c91216e652b38ad3d26fe059867ed0718` |
| muq | github.com/minecraft-linux/msa-ui-qt | `1193b63a56ac5cfb000a65b9243e726696a5055c` |
| xs | github.com/minecraft-linux/x-signin-ui-qt | `ad657f48277c340fd3b3587a0964f5873bf3b125` |

All repos were read from shallow clones on 2026-12-17. **No sign-in was attempted.** No daemon, webview or
sign-in UI was built or started, no Microsoft, Xbox or Google endpoint was contacted, no token was requested,
and no game file or data directory was opened.

## Context

M4 adds Xbox sign-in to bmac, with tokens only in the macOS Keychain (PLAN.md, M4). PLAN.md's facts table
says "Xbox sign-in (MSA) is a separate build". Before M4 is planned we need to know four things:

- which component signs the game in;
- whether that works without upstream's Qt sign-in windows;
- what a bmac UI would have to do instead;
- where tokens end up.

### Which mechanism the client uses

| Game versions | Mechanism | Source |
|---|---|---|
| 1.16.1x and older | `msa-daemon` + `msa-ui-qt`/`msa-ui-gtk` over simple-ipc Unix sockets | [cli] `src/jni/xbox_live.cpp:23-61`, `src/xbox_live_helper.cpp:50-71`; [msam] `README.md:3` |
| 1.16.20 and later, which covers **every version upstream supports on macOS arm64 (1.19.70 to 1.21.73) and 1.26.x** | The game's own XAL library asks the host to show a URL; the client runs **`mcpelauncher-webview`** as a child process | [cli] `src/jni/jni_support.cpp:106-109`, `src/jni/webview.cpp:12-26`, `src/xal_webview_qt.cpp:85-111`; [msam] `README.md:7`; macOS range [man] `README.md:26` |

- The answer is the XAL webview, not msa-daemon, not both. For an XAL-era game the client never starts the
  daemon (from reading). Its only callers are the legacy `com/microsoft/xbox/idp/interop/Interop` methods and
  the CLL telemetry those methods start. [cli] `src/xbox_live_helper.cpp:30-41`, `src/jni/xbox_live.cpp:63-71`
- The client offers both JNI classes to every game version and does not choose by version. Which call a
  given 1.26.x build makes is inside the closed game binary, which this spike did not open. The client's
  sign-in code is identical on the client `master` of 2026-12-09 (`61d957ec`) and in the bedrock-mc fork.
  See "bedrock-mc fork" in the upstream page.
- The upstream macOS app still ships `msa-daemon` and `msa-ui-qt` ([mb] `__main__.py:141,207`), and its
  Qt UI warns when the daemon is missing ([ui] `troubleshooter.cpp:57-59`). That is why "MSA is a separate
  build" looks required. For macOS-supported versions it is not.

### The XAL webview contract (what a replacement must match)

Details and citations are in `docs/upstream/xbox-sign-in.md`, "Mechanism 1".

- The client finds `mcpelauncher-webview`:
  - first in the build-time `XAL_WEBVIEW_QT_PATH` list, relative to the folder of the client binary's resolved
    path (`.` on macOS: beside the real `mcpelauncher-client`, not beside a link to it; see T-054);
  - then in `PATH`.
  [cli] `src/xal_webview_qt.cpp:14-23`; [mb] `__main__.py:139`
- It runs `mcpelauncher-webview <startUrl> <endUrlPrefix>` with `fork()`+`execv()` and blocks until the
  child exits. [cli] `src/xal_webview_qt.cpp:25-83,113-119`
- Success is exit status 0 with the final URL (starting with the prefix) on stdout. The client reads stdout
  once, up to 1024 bytes, then stderr once. A non-zero exit, a missing helper, or output without the
  prefix gives the game an empty URL and shows the client's error window. [cli] `src/xal_webview_qt.cpp:61-79,85-111`
- Exit 0 with empty stdout also gives the game an empty URL, but shows **no** error window: the output
  check only runs when the result is not empty. [cli] `src/xal_webview_qt.cpp:92,96,106`. Upstream's
  helper does exactly this when the user closes its window. It prints nothing, and `app.exec()` returns
  normally ([wv] `src/main.cpp:54`); Qt quits with status 0 when the last window closes, which is Qt
  behaviour, not code in the repos read.
- The client passes the URL to the game's `urlOperationSucceeded`. It never sees what the user types.
  [cli] `src/jni/webview.cpp:12-18`
- Upstream's helper is a ~60-line Qt 5 WebEngine program. It catches the end URL's custom scheme and
  prints the URL. [wv] `src/main.cpp:15-64`. The bedrock-mc pin adds a script that blocks WebAuthn/passkey
  prompts so Microsoft's page falls back to a password ("Fix webview hangs due to missing passkey
  support"). [bwv] `src/main.qml:19-47`

### Where tokens are stored by default

| Mechanism | Path pattern | Format | Source |
|---|---|---|---|
| XAL (applies to bmac) | Under the client's primary data dir: `~/Library/Application Support/mcpelauncher/`, or the `-dd` folder. XAL gets that folder from `LocalStorage.getPath`, `Context.getFilesDir()` and the `/data/data` rewrite | **Unknown.** File names, format and any encryption are decided by the closed game code. The client persists no XAL device key: `Ecdsa.restoreKeyAndId` returns null and a new P-256 key is made in memory | [cli] `src/jni/xbox_live.cpp:8-10,126-128`, `src/jni/main_activity.h:171-185`, `src/jni/jni_support.cpp:243`, `src/main.cpp:375-385`, `src/jni/ecdsa.cpp:27-51,88-90` |
| MSA daemon (legacy only) | `~/Library/Application Support/msa/data/accounts/account_<CID>.xml` and `.../msa/data/deviceAuth.xml` | Plain-text XML (`MsaAccount`/`MsaDeviceAuthInfo`, version 1): device token, cached tokens, and a generated device password. Not encrypted | [msad] `src/main.cpp:34-45`; [msa] `src/simple_storage_manager.cpp:23-36,88-106,150-175` |

**Can the tokens live only in the macOS Keychain?** Not with upstream as it is.

- In the XAL flow the game's own code writes the tokens through libc file I/O. The client only hands it a
  folder. Nothing in bmac or the client sees the token values.
- The only interception point found is the client's libc-shim path rewrite table
  (`shim::rewrite_filesystem_access`). [cli] `src/main.cpp:375-395`. A Keychain-only design would need a
  bmac-core change there, or in the shim, that sends XAL's files to a Keychain-backed store. That cannot be
  designed until we know which files XAL writes.
- The legacy MSA store sits behind a `StorageManager` interface that a Keychain backend could implement
  ([msa] `include/msa/storage_manager.h:21-35`), but no macOS-supported version uses it.

### Licences of the sign-in components (for S-5, subject to ADR-005)

These are recorded facts only. No conclusion is drawn here.

| Component | Licence file | Source |
|---|---|---|
| `mcpelauncher-webview` | None at [wv] or [bwv] | `git ls-files` |
| `mcpelauncher-client` | None in its repo; the manifest that builds it is GPL-3.0 | [man] `LICENSE` |
| `msa-daemon`, `msa`, `msa-daemon-client`, `simple-ipc`, `daemon-utils` | MIT | each repo's `LICENSE` |
| `file-util` | Unlicense (public-domain dedication) | [fu] `LICENSE` |
| `msa-ui-qt`, `msa-ui-gtk` | GPL-3.0 | [muq] `LICENSE`; `msa-ui-gtk` `LICENSE` |
| `x-signin-ui-qt` | `LICENSE` GPL-3.0, plus `LICENSE.org` MIT (from its `playdl-signin-ui-qt` history) | [xs] `LICENSE`, `LICENSE.org` |
| `msa-manifest` | None | – |

## Options

No option was built or measured; they are compared on the source above.

**A. bmac ships its own `mcpelauncher-webview`.** The client finds and runs it through the existing
contract, so bmac-core needs no code change, only where the binary is placed.

- What it is: a small bmac-owned helper that shows Microsoft's page in a WKWebView, catches the end-URL
  scheme and prints the URL. It is either a standalone Rust (wry/tao) program, or a thin relay to the
  running bmac app, which opens a Tauri webview window.
- What it keeps: the UI is bmac's. bmac never sees credentials, only the final redirect URL.
- Open points:
  - The relay variant needs its own IPC between the helper and the app.
  - Licence of a bmac binary that the GPL client execs is for ADR-005.

**B. Build bmac-core with `XAL_WEBVIEW_USE_CLI=ON` and `XAL_WEBVIEW_USE_QT=OFF`.** The client then prints the
start URL on its own stdout and reads the final URL from its own stdin. bmac already owns both pipes,
because it starts the client as a child. [cli] `src/xal_webview_cli.cpp:4-10`, `src/xal_webview_factory.cpp:5-14`

- No helper binary.
- Costs:
  - bmac must pick the prompt out of the game log on stdout.
  - stdin becomes reserved, which clashes with the client's `--stdin-import` (see `docs/upstream/client-cli.md`).
  - Upstream's packaged builds do not use this mode, so it is less tested.

**C. Patch bmac-core to call bmac directly**, for example over the bedrock-mc agent socket, which has no
sign-in commands today. This gives the cleanest IPC, but it is a core patch to carry on every rebase.

**D. Keep upstream's Qt `mcpelauncher-webview` next to the client.**

- Zero work, and it is what the bedrock-mc script does ([bmc] `scripts/build-macos-client.sh:2-3`).
- Costs:
  - The UI is not bmac's.
  - On Apple silicon it means bundling the x86_64 Qt 5 WebEngine build that upstream's app ships, or
    building Qt WebEngine for arm64. [mb] `__main__.py:139,208`, `.github/workflows/m1.yml:262`

**E. Use msa-daemon / msa-ui-qt or x-signin-ui-qt.** Rejected:

- msa-daemon only serves game 1.16.1x and older.
- `x-signin-ui-qt` is a standalone window that nothing in the pinned upstream or fork uses
  (`docs/upstream/xbox-sign-in.md`, "Other sign-in components").

## Decision

1. **The sign-in mechanism for bmac is the XAL webview.** The flow runs without `msa-ui-qt`,
   `x-signin-ui-qt` and `msa-daemon`. The client needs none of them for game 1.16.20+. bmac-core
   does not need to build or bundle MSA.
2. **M4 takes option A**: a bmac-owned replacement for `mcpelauncher-webview`, with B as the fallback if a
   separate helper binary turns out to be a problem.
3. **Tokens only in the Keychain (PLAN M4) cannot be met by configuration.** Before M4 is planned, one more
   spike must find the file names XAL writes in the data dir. Nasir signs in by hand; the agent lists file
   names only and reads no contents. After that spike, a separate ADR chooses one of:
   - a bmac-core shim redirect to a Keychain-backed store;
   - a per-profile data dir with tight permissions;
   - relaxing the M4 rule (Nasir's call).

### What a bmac-owned UI must implement (option A)

1. **An executable named `mcpelauncher-webview`** in a folder the client searches. bmac-core's build sets
   `XAL_WEBVIEW_QT_PATH`, so bmac chooses that folder. [cli] `src/xal_webview_qt.cpp:14-23`, `CMakeLists.txt:62-65`
2. **argv**: `argv[1]` is the start URL, `argv[2]` the end-URL prefix. Ignore stdin (it is closed).
   [cli] `src/xal_webview_qt.cpp:44,55-56,113-119`
3. **Show the start URL** in a webview: WKWebView, through Tauri/wry.
4. **Catch navigation** to any URL starting with the end prefix (a custom scheme), without loading it.
   This is WKWebView's equivalent of the Qt scheme handler in [wv] `src/main.cpp:29-34,58-64`.
5. **On success**: write the whole URL plus newline to stdout in one `write` of at most 1024 bytes, then exit 0.
   [cli] `src/xal_webview_qt.cpp:26,61-76`
6. **On cancel or error**: exit non-zero. Exit 0 with no output fails silently: the game gets an empty URL
   and the client shows no error. [cli] `src/xal_webview_qt.cpp:72-79,96,106`. Keep stderr short: the
   client reads one 1024-byte chunk, and a full stderr pipe would block both processes. [cli] `src/xal_webview_qt.cpp:64-79`
7. **Treat the end URL as a secret**: it carries the authorization result. Do not log it or keep it.
   Never inject scripts that read form fields (hard rule 2).
8. **Passkeys**: decide whether to allow WebAuthn in WKWebView or to block it as the fork does.
   [bwv] `src/main.qml:19-47`. Check how WKWebView behaves with Microsoft's passkey prompt in M4, with
   Nasir signing in.
9. **Window behaviour**: the client blocks until the helper exits. The window must come to the front over
   the full-screen game and must always end (close means cancel).
10. **Sign-out and account switch**: there is no host-side API for these. With XAL they mean removing XAL's
    state files in the data dir, which waits on the follow-up spike in decision 3.

### Questions for Nasir

1. **Keychain-only tokens (M4).** Upstream cannot keep XAL tokens only in the Keychain without a bmac-core
   patch, and the files are not yet identified. Do you accept the follow-up spike? It needs you to sign in
   once by hand; the agent then lists file names in the data dir without reading them. Or should M4 relax
   the rule?
2. **Option A vs B.** Is an extra helper executable inside the bmac app bundle acceptable (A)? Or do you
   prefer the stdin/stdout mode (B), which gives up `--stdin-import`?
3. **Licences (for ADR-005).**
   - `mcpelauncher-webview` has no licence file.
   - `mcpelauncher-client` has none in its own repo; its manifest is GPL-3.0.
   - `x-signin-ui-qt` carries both GPL-3.0 and MIT files.
   - A bmac helper the GPL client execs is a separate question.
   All are flagged, not decided.

## Consequences

- M4 needs no MSA build, no Qt and no simple-ipc in bmac or bmac-core. The macOS sign-in surface is one
  argv/stdout contract.
- M4's sign-in tests can run against a fake helper with fixture URLs, and the client contract can be
  tested without Microsoft. A real sign-in stays manual (Nasir).
- The 1024-byte, single-read stdout limit is a hard constraint on upstream's client. bmac-core's client reads
  stdout and stderr to end of file (T-053), and the helper allows 64 KiB; a real result exceeds 512 bytes (T-054).
- Still to check:
  - XAL's file names in the data dir (decision 3).
  - Whether 1.26.x calls `BrowserLaunchActivity.showUrl` (needs a 1.26.x game on disk, S-1).
  - The unsolved "drowned"/403 sign-in failures that upstream's macOS release notes list, which may hit
    bmac too. [mb] `.github/workflows/main.yml:896-903`
  - The client keeps no XAL device key between runs ([cli] `src/jni/ecdsa.cpp:88-90`). Whether that is
    related is unknown.
