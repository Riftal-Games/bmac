# Xbox (Microsoft account) sign-in under mcpelauncher

How the game gets a Microsoft account sign-in when it runs under `mcpelauncher-client`, read from upstream
source on 2026-12-17 (spike S-3). Nothing here was run: no daemon, webview or sign-in UI was started, no
Microsoft, Xbox or Google endpoint was contacted, no token was requested and no game file was opened.
Source wins where it and the docs disagree; the differences are listed at the end.

There are two mechanisms in the source tree:

1. **XAL webview.** For game 1.16.20 and later the game's own Xbox Authentication Library (XAL, inside
   `libminecraftpe.so`) does the sign-in. It only asks the host to show a URL in a browser and hand back the
   final redirect URL. The client does that by starting `mcpelauncher-webview` as a child process.
2. **MSA daemon.** For game 1.16.1x and older, the client talks over a Unix socket to `msa-daemon`, which
   holds the accounts and starts `msa-ui-qt` (or `msa-ui-gtk`) for the login page.

## Sources

The client, manifest, macOS builder and bedrock-mc keys are the ones `docs/upstream/client-cli.md` uses
(S-2), at the same commits. Every row below cites `[key] path:line`.

| Key | Repo | Commit | Why this commit |
|---|---|---|---|
| man | github.com/minecraft-linux/mcpelauncher-manifest | `fb58aa2dbd966573844fc3fe53dadcddb6719009` (2026-10-29) | Same as S-2: head of `ng`, tags `v1.8.7`/`v1.8.8` |
| cli | github.com/minecraft-linux/mcpelauncher-client | `78904982c13d7bcec7af4b572b18cac83d930d31` (2026-09-15) | Pinned by `man`. The sign-in files listed under "Client files" are identical on client `master` `61d957ec46080c3a9ee0ba14cf9f71ab1cf04642` (2026-12-09) |
| fu | github.com/minecraft-linux/file-util | `47193f42d10f0bb4bfcab021f305acb6f76192a0` | Pinned by `man` |
| wv | github.com/freundTech/mcpelauncher-webview | `cbd635c191184a9cec847dc67b473268a5222f30` (2020-10-19) | Pinned by `man`; also the repo's `master` head |
| mdc | github.com/minecraft-linux/msa-daemon-client | `ceb3857508d847cafe77283231634e4ea3c52713` | Pinned by `man` |
| ipc | github.com/MCMrARM/simple-ipc | `e71fdbdb8650454f04f798f35c8e33a9e1a18a6a` | Pinned by `man` |
| du | github.com/minecraft-linux/daemon-utils | `5b1f1bba4b360bba660070f6787af9b67985fae0` | Pinned by `man` |
| msam | github.com/minecraft-linux/msa-manifest | `dc2c2d6edb72613239307760da084768dedf4908` (2025-09-28) | `master` head; the macOS build uses `master` by default ([mb] `.github/workflows/main.yml:19-24`) |
| msad | github.com/minecraft-linux/msa-daemon | `d5922bad7d11b1ebba706de2a1f924a1f1a9676c` (2019-04-25) | Pinned by `msam`; also `master` head |
| msa | github.com/minecraft-linux/msa | `fb69b65c91216e652b38ad3d26fe059867ed0718` (2023-03-25) | Pinned by `msam`; also `master` head |
| muq | github.com/minecraft-linux/msa-ui-qt | `1193b63a56ac5cfb000a65b9243e726696a5055c` (2022-08-29) | Pinned by `msam`; also `master` head |
| mug | github.com/minecraft-linux/msa-ui-gtk | `65e4761a9e6552377f0afae803b631b961a790a1` (2018-07-04) | Pinned by `msam`; also `master` head |
| ipcm | github.com/MCMrARM/simple-ipc | `fb5734e27a98e94bbffd329be469da7e9071d5de` | Pinned by `msam`. `src/` and `include/` are identical to `ipc` (checked with `diff -r`) |
| dum | github.com/minecraft-linux/daemon-utils | `f380f5b1c0fb4b38db067d800e6916dc8c568264` (2020-06-24) | Pinned by `msam`; this is the copy `msa-daemon` and `msa-ui-qt` are built with. `diff -r` against `du`: `server/` sources are identical. `client/src/daemon_launcher.cpp` differs only in `#ifdef __APPLE__` (here) vs `#if defined(__APPLE__) \|\| defined(__FreeBSD__)` (`du`), lines 9 and 62, which is the same code on macOS. Both `CMakeLists.txt` files differ only in `cmake_minimum_required` and a trailing newline |
| xs | github.com/minecraft-linux/x-signin-ui-qt | `ad657f48277c340fd3b3587a0964f5873bf3b125` (2026-11-09) | Default branch `main` head |
| mb | github.com/minecraft-linux/macos-builder | `3b132e6594adf3d21a48a04cda6ab214830fd992` (2026-09-19) | Same as S-2 |
| ui | github.com/minecraft-linux/mcpelauncher-ui-qt, branch `ng` | `62fba0d760dcabcf8aa9b54e5539fc8d8fd140a9` | Same as S-2 |
| uim | github.com/minecraft-linux/mcpelauncher-ui-manifest, branch `ng` | `2e9fdafd374127385158d714e24f29da36cf276a` | Same as S-2 |
| bmc | github.com/bedrock-mc/mcpelauncher-manifest | `ecc69c3c88b93b09d20ec03082eb16a8e19a8c5a` (2026-12-10) | Same as S-2 |
| bcli | github.com/bedrock-mc/mcpelauncher-client | `7834737b90756b57eec84914699f189322018c0b` | Same as S-2 |
| bwv | github.com/freundTech/mcpelauncher-webview (commit served from the repo's fork network) | `2241325232e96d17c9c8b5ac507b4ce7475d91f4` (2026-12-09) | Pinned by `bmc`. Not on `master` of that repo |
| docs | github.com/minecraft-linux/minecraft-linux.github.io (source of minecraft-linux.github.io) | `2ecb4b15c6f61ffc20716e2137e39c65fad2a0ce` (2026-06-26) | Default branch head |

## Which mechanism a game version uses

| Game version | JNI class the client offers | Mechanism | Source |
|---|---|---|---|
| 1.16.1x and older | `com/microsoft/xbox/idp/interop/Interop` (`InvokeMSA`, `InvokeAuthFlow`) | MSA daemon | [cli] `src/jni/xbox_live.h:8-10`, `src/jni/jni_descriptors.cpp:233-239`, `src/jni/xbox_live.cpp:23-61` |
| 1.16.20 to 1.16.210 | `com/microsoft/xal/browser/WebView.showUrl` | XAL webview | [cli] `src/jni/jni_support.cpp:106-107`, `src/jni/webview.h:5-10` |
| 1.16.220 and later (includes every macOS arm64 version, 1.19.70 to 1.21.73, and 1.26.x) | `com/microsoft/xal/browser/BrowserLaunchActivity.showUrl` | XAL webview | [cli] `src/jni/jni_support.cpp:108-109`, `src/jni/webview.h:12-18`, `src/jni/jni_descriptors.cpp:380-382`; macOS arm64 range: [man] `README.md:26` |

- The client registers all three classes for every game version; it does not choose by version. The
  game calls whichever one its own code uses. [cli] `src/jni/jni_support.cpp:73-74,106-109`
- The version boundaries in the table come from the comments in [cli] `src/jni/jni_support.cpp:106,108`
  and [msam] `README.md:3,7`. Which method a given 1.26.x build calls is in the closed game binary; this
  spike opened no game file.
- In the client, `msa-daemon` is reached only through `XboxLiveHelper`. Its entry points are the legacy
  `Interop` methods and CLL telemetry, which is set up only by `Interop.InitCLL`/`LogCLL`. So with an
  XAL-era game the daemon is never started (from reading; not run). [cli] `src/xbox_live_helper.cpp:30-41,50-66,93-108`, `src/jni/xbox_live.cpp:63-71`, `src/cll_upload_auth_step.cpp:11-25`
- The client still looks up the daemon path at start-up (a `PATH` search; no process starts) and prints it
  for `-v`. [cli] `src/xbox_live_helper.cpp:16-28`, `src/main.cpp:711`
- The upstream Qt UI's troubleshooter warns "MSA daemon could not be found" when that path is empty,
  whatever the game version. [ui] `troubleshooter.cpp:57-59`
- Both mechanisms are linked into every client build: `msa-daemon-client` is always linked, and the XAL
  Qt webview launcher is on by default. [cli] `CMakeLists.txt:10-11,57-61`

## Mechanism 1: XAL webview (`mcpelauncher-webview`)

### Process model

```text
game (XAL in libminecraftpe.so)
  -> JNI BrowserLaunchActivity.showUrl(startUrl, endUrl, ...)            [inside mcpelauncher-client]
     -> XalWebViewFactory::createXalWebView()->show(startUrl, endUrl)
        -> fork() + execv("<path>/mcpelauncher-webview", [path, startUrl, endUrl])
           child shows the page; on navigation to endUrl prints it and exits
        <- parent reads stdout, waitpid()
  <- JNI urlOperationSucceeded(handle, finalUrl, false, "webkit-noDefault::0::none")
```

| Fact | Source |
|---|---|
| The JNI `showUrl` methods create a webview, call `show(startUrl, endUrl)` and pass the returned string to the game's `urlOperationSucceeded` with `false` and `"webkit-noDefault::0::none"` | [cli] `src/jni/webview.cpp:4-26` |
| The implementation is chosen at compile time: Qt (`XAL_WEBVIEW_USE_QT`, default ON) wins over CLI (`XAL_WEBVIEW_USE_CLI`, default OFF); with neither, `show` throws | [cli] `src/xal_webview_factory.cpp:5-19`, `CMakeLists.txt:52-61` |
| Despite the name, the "Qt" implementation contains no Qt code: it runs an external program | [cli] `src/xal_webview_qt.cpp:1-12,25-83` |
| One child process per sign-in request, started with `fork()` + `execv()`. stdin, stdout and stderr are pipes | [cli] `src/xal_webview_qt.cpp:28-53` |
| The call is synchronous: the parent blocks on the stdout read and then `waitpid()` until the child exits | [cli] `src/xal_webview_qt.cpp:54-74` |

### Finding the program

- The program name is `mcpelauncher-webview`. The client first looks in the build-time list `MCPELAUNCHER_WEBVIEW_PATH`
  (set from the CMake option `XAL_WEBVIEW_QT_PATH`). Relative entries in that list are resolved against the
  folder of the client binary. It then looks in `PATH` (`/bin:/usr/bin` if `PATH` is empty).
  [cli] `src/xal_webview_qt.cpp:14-23`, `CMakeLists.txt:62-65`; [fu] `src/EnvPathUtil.cpp:14-35,73-100`
- Packaged macOS builds set `-DXAL_WEBVIEW_QT_PATH=.`, so it is looked up next to the client in
  `Contents/MacOS/`. [mb] `__main__.py:139,175`, `.github/workflows/m1.yml:262`
- If it is not found, `show` reports "mcpelauncher-webview not found" through the client's error window and
  returns an empty URL to the game. [cli] `src/xal_webview_qt.cpp:87-90,107-110`

### Interface (the whole "protocol")

| Item | Value | Source |
|---|---|---|
| Transport | argv in, stdout out, exit status | [cli] `src/xal_webview_qt.cpp:25-83,113-119` |
| argv | `argv[0]` = program path, `argv[1]` = start URL, `argv[2]` = end URL prefix. The helper's parameter names say `title`/`description`, but `show` passes the two URLs | [cli] `src/xal_webview_qt.cpp:91,113-119`; [wv] `src/main.cpp:20-27` |
| Success | Exit status 0, stdout = the full URL the browser was sent to, starting with the end URL prefix. Surrounding whitespace is trimmed | [cli] `src/xal_webview_qt.cpp:72-76,92` |
| Output check | Must start with the prefix and use only `A-Za-z0-9-_.~!*'();:@&=+$,/?%#[]` and space. Otherwise the client searches stdout for the prefix, cuts the URL out of it, returns that and shows a warning; with no prefix it is an error | [cli] `src/xal_webview_qt.cpp:93-105` |
| Failure | Non-zero exit: the client raises an error containing the child's stdout and stderr, shows it in the error window, and returns `""` to the game | [cli] `src/xal_webview_qt.cpp:77-79,107-110` |
| Empty success | Exit 0 with empty stdout: the output check is skipped because it requires a non-empty result, so the client returns `""` to the game and shows no error window | [cli] `src/xal_webview_qt.cpp:92,96,106` |
| Read limit (upstream) | stdout is read with one `read()` of at most 1024 bytes, then stderr with one `read()` of at most 1024 bytes. Anything after the first chunk is ignored | [cli] `src/xal_webview_qt.cpp:26,61-67` |
| Read limit (bmac-core) | None. stdout and stderr are read together with `poll` until the helper closes both, 4096 bytes at a time | Riftal-Games/mcpelauncher-client `bmac` @ `a9ffdf2`, `src/xal_webview_qt.cpp` (patches.md) |
| Failure (bmac-core) | A non-zero exit, a helper killed by a signal, or a failed `poll` or `waitpid` raises an error with the exit status or signal and the helper's stderr. stdout is never quoted, because it carries the sign-in result | Riftal-Games/mcpelauncher-client `bmac` @ `17d59f7`, `src/xal_webview_qt.cpp` |
| stdin | A pipe whose write end the parent closes at once; the child gets EOF | [cli] `src/xal_webview_qt.cpp:44,55-56` |
| CLI variant | With `XAL_WEBVIEW_USE_CLI` the client prints `Please open "<start>" in your Webbrowser and sign in` and a second line naming the prefix on its own stdout, then reads one line from its own stdin as the final URL | [cli] `src/xal_webview_cli.cpp:4-10` |

Consequences of upstream's read limit: a final URL longer than 1024 bytes, or one that arrives in more than one
`write`, is cut, and a child that writes more to stderr than the pipe holds before it exits blocks, because the
parent is still waiting on stdout. A scratch harness around `exec_get_stdout` showed both on upstream's code and
neither on bmac-core's (T-053).

### Where the UI is invoked

The UI is invoked when the game calls `showUrl`, in the program `mcpelauncher-webview`. [cli] `src/jni/webview.cpp:12-18`

What upstream's program does ([wv]):

- Takes exactly two positional arguments, else exits -1. [wv] `src/main.cpp:18-25`
- Registers the end URL's scheme as a custom scheme and installs a handler on the default Qt WebEngine
  profile. [wv] `src/main.cpp:29-34`
- Opens a QML window (4/5 of the screen) with a `WebEngineView` at the start URL. [wv] `src/main.cpp:36-54`, `src/main.qml:7-19`
- When a request to that scheme starts with the end URL, prints the URL plus newline to stdout and
  quits with status 0. [wv] `src/main.cpp:58-64`
- If the user closes the window, the app exits without printing anything. The program sets no exit
  code; `app.exec()` returns normally ([wv] `src/main.cpp:54`), and Qt quits with status 0 when the last
  window closes (Qt behaviour, not code in the repos read). That is the "Empty success" case above: the
  game gets an empty URL and the client shows no error. The macOS release notes say the
  in-game error "drowned" also covers "you closed the webview window without sign in". [mb] `.github/workflows/main.yml:896-898`
- Builds against Qt 5 (`Qt5::WebEngineWidgets`). [wv] `CMakeLists.txt:17-20`. The macOS app builds it in
  the x86_64 pass and ships it in `Contents/MacOS/`. [mb] `__main__.py:139,175,204,208`. The arm64 client
  is built with `-DBUILD_UI=OFF`, which also skips the webview. [mb] `.github/workflows/m1.yml:262`; [man] `CMakeLists.txt:114-117`

The client does not inject anything into the page and never sees form input. It receives only the final
redirect URL. [cli] `src/xal_webview_qt.cpp:85-111`

### Device key used by XAL

XAL asks the host for an ECDSA P-256 key through `com/microsoft/xal/crypto/Ecdsa`. The client generates it
with OpenSSL in memory. `restoreKeyAndId` always returns null, so the client persists no key between runs.
[cli] `src/jni/ecdsa.h:17,28`, `src/jni/ecdsa.cpp:27-51,88-90`. The macOS release notes record unsolved
sign-in failures: requests are signed by an ECDSA key and "the second request using the token for sisu auth
are always rejected ... with http code 403". [mb] `.github/workflows/main.yml:896-903`

### Where XAL keeps state

- XAL is given the client's primary data directory (default `~/Library/Application Support/mcpelauncher/`,
  or `-dd`) through three routes:
  - `com/microsoft/xboxlive/LocalStorage.getPath` and `Interop.GetLocalStoragePath`. [cli] `src/jni/xbox_live.h:70-75`, `src/jni/xbox_live.cpp:8-10,126-128`
  - `Context.getFilesDir()`/`getCacheDir()`. [cli] `src/jni/main_activity.h:171-185`, `src/jni/jni_support.cpp:243`
  - The libc-shim rewrite of `/data/data/...` paths. [cli] `src/main.cpp:375-385`
- What XAL writes there (file names, format, encryption) is decided by the closed game code. It is not in
  any repo read, and no game file or data directory was opened for this spike. Unknown.
- The game's file I/O goes through libc-shim's `rewrite_filesystem_access` table, which the client fills.
  That table is the only place in the client where such paths can be redirected.
  [cli] `src/main.cpp:375-395`

### bedrock-mc fork

- The fork's sign-in code is the same as upstream: `xal_webview*.{h,cpp}`, `jni/webview.*`,
  `xbox_live_helper.*`, `jni/xbox_live.cpp`, `jni/ecdsa.cpp` and `jni/main_activity.h` are byte-identical
  between [cli] and [bcli]. The CMake XAL options are the same lines, moved down. [bcli] `CMakeLists.txt:60-72`
- The fork's macOS script builds only the client (`-DBUILD_UI=OFF -DBUILD_WEBVIEW=OFF`) with
  `-DXAL_WEBVIEW_QT_PATH=.` and installs it into an existing upstream app, whose webview "stay[s] as
  shipped". [bmc] `scripts/build-macos-client.sh:2-3,9-15,25-31`
- [bmc] pins a newer webview, [bwv] ("Fix webview hangs due to missing passkey support").
  - It moves to Qt 6. [bwv] `CMakeLists.txt:17-20`
  - It injects a script that makes `navigator.credentials.get` reject every WebAuthn (`publicKey`)
    request with `NotAllowedError`, so Microsoft's page falls back to a password. [bwv] `src/main.qml:19-47`
  - `src/main.cpp` is unchanged from [wv] (compared with `diff`).
- The fork's agent socket (`--agent-socket`) has no sign-in commands: `src/agent_server.cpp` has no match for
  `xal`, `login`, `signin`, `xbox` or `webview`. [bcli] `src/agent_server.cpp`

## bmac's helper (T-052, T-054)

bmac ships its own `mcpelauncher-webview`, built from `crates/signin-window` (ADR-003 option A). Its argv and exit
status are in T-052. It writes the result line, at most 64 KiB (`STDOUT_LINE_LIMIT`), with `write_all`.
bmac-core's client reads to end of file, so neither the line's length nor the number of writes matters; the limit
only stops a page that redirects to an absurd URL. The limit was `PIPE_BUF`
(512 bytes) in T-052, which failed on a real Microsoft result, then 1024 bytes in T-054 to fit upstream's single
read.

### Where it sits

- Beside the real client binary: `build/mcpelauncher-client/mcpelauncher-webview` in the engine install
  (core-build.md, "Install layout").
- bmac-core is configured with `XAL_WEBVIEW_QT_PATH=.`, so the client looks in its own folder before `PATH`. That
  folder comes from `_NSGetExecutablePath` followed by `realpath`. [fu] `src/EnvPathUtil.cpp:14-35`
- The game runs from the helper bundle `bmac.app` (T-049), whose `Contents/MacOS/bmac` is a symbolic link to the
  client. Because of the `realpath`, a client started through that link looks beside the real binary, not in
  `Contents/MacOS/`. Nothing is put in the bundle.
- `launcher-core`'s `gamebundle::ensure` (`bmac game-bundle`) refuses a client with no executable
  `mcpelauncher-webview` beside it, and writes nothing. Without the helper, the game's "Sign in" fails with
  "Llama (0x80070057)" and the client logs "mcpelauncher-webview not found".

### How it gets there

`scripts/fetch-core.sh` runs `cargo build --release -p signin-window` on every run, including a cache hit, and
copies the binary beside the client if it differs. The copy goes to a temporary name and is renamed into place,
so a game already running from that install keeps a whole file. The engine cache is shared between launcher
worktrees, so it holds the helper of whichever worktree ran the script last.

### Live checks

On 1.26.71.1, started through the helper bundle.

- Cancel: pass, windowed and full screen. "Sign in now" opened the window; Cmd+W closed it, and the game showed
  "Failed to login … Llama (0x80070057)" with OK. No hang, and no helper left running. In full screen the client
  logged exit status 1, "sign-in window closed".
- Full screen: pass on the game. The first try failed: with the game in macOS full screen, the helper became the
  active app, macOS switched to the desktop Space, and the window was on no visible Space. A regular app that is
  activated while another app's full-screen window is in front makes macOS switch Spaces. The helper therefore
  runs as an accessory app (`ACTIVATION_POLICY` in `crates/signin-window`): no Dock icon or menu bar of its own,
  and its window opens on the Space in front. With that change, "Sign In" in the full-screen game opened the window
  in front of the game on its Space, through to Microsoft's email page.
- Paste: not tried, so as not to overwrite the clipboard. Cmd+W works in accessory mode, so the menu's key
  equivalents reach the window, and the Edit menu's are expected to as well.
- Passkeys: not tried.
- 512-byte cap: failed. A real result did not fit, and the helper exited 2 ("sign-in result is too long to deliver
  in one piece").
- 1024-byte limit: pass on a real sign-in (2026-12-19).
- Read to end of file, 64 KiB limit: pass (2026-12-19, T-053). On the engine built only from Riftal-Games
  repositories (bmac-core `7ca5bca`, client `8e5b290`), a real sign-in completed and the game showed the signed-in
  profile.

## Mechanism 2: MSA daemon (game 1.16.1x and older)

Recorded for completeness; it does not apply to any version upstream supports on macOS arm64.

### Process model

```text
mcpelauncher-client --(Unix socket <data home>/msa/service)--> msa-daemon --(Unix socket <data home>/msa/.ui_service)--> msa-ui-qt | msa-ui-gtk
```

| Fact | Source |
|---|---|
| The client finds `msa-daemon` like the webview: build-time `MSA_DAEMON_PATH` (relative to the client folder), then `PATH`. The macOS build sets `.` | [cli] `src/xbox_live_helper.cpp:16-25`; [man] `CMakeLists.txt:165-167`; [mb] `__main__.py:139` |
| The client connects lazily, at the first MSA call | [cli] `src/xbox_live_helper.cpp:30-41` |
| Data home on macOS is `NSApplicationSupportDirectory` (`~/Library/Application Support`); the MSA folder is `<data home>/msa` | [fu] `src/EnvPathUtil_MacOS.mm:4-14`; [mdc] `include/msa/client/service_launcher.h:17-19` |
| Socket path is `<msa folder>/service`. The daemon is started as `msa-daemon -d <msa folder> -x` (`-x`: exit when the last client disconnects) | [mdc] `include/msa/client/service_launcher.h:22-27`; [msad] `src/main.cpp:34-46`; [dum] `server/include/daemon_utils/auto_shutdown_service.h:36-44` (same lines in [du]) |
| Start: if the socket exists and connects, it is reused. Otherwise the client removes it, `fork()`s, `setsid()`s, `chdir("/")`s and `execv()`s the daemon, then waits up to 10 s (kqueue on macOS) for the socket to appear or the process to exit | [du] `client/src/daemon_launcher.cpp:27-46,48-111,193`, `client/include/daemon_utils/daemon_launcher.h:22` |
| If the connection drops, the client starts the daemon again | [du] `client/include/daemon_utils/launchable_service_client.h:36-41` |
| The daemon looks for `msa-ui-gtk` first, then `msa-ui-qt` (build-time `MSA_UI_APP_PATH`, then `PATH`) | [msad] `src/main.cpp:12-30`; [msam] `CMakeLists.txt:67-88` |
| The UI is started the same way: `<ui> -p <msa folder>/.ui_service -m <msa folder>/service -x`, with the working directory set to the UI's folder | [msad] `src/MsaUiLauncher.h:12-18`, `src/main.cpp:39-43` |
| The macOS app builds MSA with the Qt UI (`-DENABLE_MSA_QT_UI=ON -DMSA_UI_PATH_DEV=OFF`) and ships `msa-ui-qt` | [mb] `__main__.py:141,207` |

### Transport and framing (simple-ipc)

| Item | Value | Source |
|---|---|---|
| Socket | `AF_UNIX`, `SOCK_STREAM`. Paths longer than `sockaddr_un.sun_path` are refused ("Path is too long") | [ipc] `src/unix/client/unix_service_client.cpp:9-26` |
| Handshake | The first message is the RPC `.hello` with `{"version": 1, "encodings": ["json_cbor", "json"]}`, sent as JSON. Until its reply arrives, the client fails every other call with `no_hello_reply` | [ipc] `src/client/service_client.cpp:15-17,30-41,70-87`, `src/common/encoding/encodings.cpp:9-14,31-33`, `include/simpleipc/common/version.h:6` |
| Negotiation | The server picks the first encoding in the client's list that it knows. It replies `{"version": 1, "encoding": <name>}` in the old encoding, then switches. With these two builds that is `json_cbor` | [ipc] `src/server/default_rpc_handler.cpp:15-29` |
| `json` framing | One JSON object per line (`\n`, or `\0`). Request `{"id","method","params"}`, response `{"id","result"}`, error `{"id","error":{"code","message","data"}}` | [ipc] `src/common/encoding/encoding_json.cpp:9-50,52-74` |
| `json_cbor` framing | Unsigned LEB128 varint length, then a CBOR array: request `[id, method, params]`, response `[id, result]`, error `[id, code, message, data]` | [ipc] `src/common/encoding/encoding_json_cbor.cpp:8-63`, `src/common/encoding/varint.cpp:7-32` |
| Size limit | 512 KiB per message | [ipc] `src/common/connection_internal.h:20,27`, `src/common/encoding/encoding_json.cpp:38-39` |

### Message types: client to daemon (`<msa folder>/service`)

| Method | Params | Result | Source |
|---|---|---|---|
| `msa/get_accounts` | none | `{"accounts":[{"cid","username"}]}` | [mdc] `src/service_client.cpp:5-13`; [msad] `src/MsaService.cpp:29-40` |
| `msa/add_account` | `cid`, `puid`, `username`, `token` (XML) | `null` | [mdc] `src/service_client.cpp:15-23`; [msad] `src/MsaService.cpp:42-56` |
| `msa/remove_account` | `cid` | `null` | [mdc] `src/service_client.cpp:25-29`; [msad] `src/MsaService.cpp:58-69` |
| `msa/pick_account` | `client_id`?, `cobrandid`? | `{"cid"}`. With no stored account it goes straight to the browser login | [mdc] `src/service_client.cpp:31-42`; [msad] `src/MsaService.cpp:71-90` |
| `msa/add_account_browser` | as `pick_account` | `{"cid"}` (daemon only; not in the client library) | [msad] `src/MsaService.cpp:25,92-115` |
| `msa/request_token` | `cid`, `scope{address, policy_ref}`, `client_id`?, `silent`? | `{"scope","created","expires","type"}` plus `binary_token` (`urn:passport:compact`) or `xml_data`+`binary_secret` (`urn:passport:legacy`) | [mdc] `src/service_client.cpp:44-59`; [msad] `src/MsaService.cpp:136-208` |

The client uses `pick_account`, then `request_token` for scope `user.auth.xboxlive.com`/`mbi_ssl` with the
Minecraft Android client id. For CLL telemetry it also requests `vortex.data.microsoft.com`.
[cli] `src/xbox_live_helper.cpp:13-14,58-71,110-118`

Error codes: -100 no such account, -101 account exists, -102 must show UI (silent request), -110 server
error, -200 internal, -201 UI could not start, -501 cancelled by the user. [mdc] `include/msa/client/error.h:10-19`;
[msad] `src/MsaErrors.h:5-12`; [muq] `src/loginuihandler.cpp:34,52`

### Message types: daemon to UI (`<msa folder>/.ui_service`)

| Method | Params | Result | Source |
|---|---|---|---|
| `msa/ui/pick_account` | `accounts:[{cid, username}]` | `{"cid"}` or `{"add_account": true}`; error -501 on cancel | [msad] `src/MsaUiClient.cpp:17-34`; [muq] `src/loginipcservice.cpp:8,23-28`, `src/loginuihandler.cpp:24-40` |
| `msa/ui/open_browser` | `url` | `{"properties": {name: value}}`; error -501 on cancel | [msad] `src/MsaUiClient.cpp:5-15`; [muq] `src/loginipcservice.cpp:9,30-32`, `src/loginuihandler.cpp:42-58` |
| `msa/ui/exit` | none | `null`; UI quits | [muq] `src/loginipcservice.cpp:7,18-21` |

### Where the UI is invoked

- On `pick_account` with accounts, or on a browser login, the daemon starts the UI process (if not
  running) and sends `msa/ui/*`. [msad] `src/MsaUiHelper.cpp:5-45`, `src/MsaService.cpp:71-115`
- A browser login opens `https://login.live.com/ppsecure/InlineConnect.srf?id=80604` with
  `platform=android2.1.0504.0524` and the client and cobrand ids. [msad] `src/MsaService.cpp:13,92-101`;
  [msa] `src/network/server_config.cpp:6,10`
- A silent token request that needs UI returns -102. A non-silent one opens the error's
  `inline_auth_url`. [msad] `src/MsaService.cpp:155-182`
- `msa-ui-qt` loads the URL in a `QWebEngineView` after deleting all cookies. It injects a script that
  defines `window.webkit.messageHandlers.Property/FinalNext/FinalBack`; Microsoft's page calls these.
  `Property` collects name/value pairs, `FinalNext` accepts and `FinalBack` cancels. [muq] `src/webloginwindow.cpp:14-86`, `src/injectjs.js:15-45`
- The daemon reads `CID`, `PUID`, `Username`, `DAToken`, `DASessionKey`, `DAStartTime` and `DAExpires` from
  those properties. [msad] `src/MsaService.cpp:106-134`

### Where the daemon stores tokens

| What | Path | Format | Source |
|---|---|---|---|
| Accounts | `~/Library/Application Support/msa/data/accounts/account_<CID>.xml` (folder created 0700) | XML `<MsaAccount version="1">` with `CID`, `PUID`, `Username`, `DaToken`, `CachedToken`*. Plain text, not encrypted | [msad] `src/main.cpp:34,41-45`; [msa] `src/simple_storage_manager.cpp:17-36,150-175` |
| Device identity | `~/Library/Application Support/msa/data/deviceAuth.xml` | XML `<MsaDeviceAuthInfo version="1">` with `PUID`, `Membername`, `Password` (random, generated once) and `Token`. Plain text | [msa] `src/simple_storage_manager.cpp:26-28,88-106`, `src/device_auth.cpp:17-20`, `src/login_manager.cpp:15-28` |

Storage sits behind the `msa::StorageManager` interface (`readAccount`, `saveAccount`, `removeAccount`,
device auth); `SimpleStorageManager` is the only implementation. [msa] `include/msa/storage_manager.h:21-35`

## Other sign-in components

- **`msa-ui-gtk`**: the GTK alternative to `msa-ui-qt`, with the same `msa/ui/*` service plus a WebKit
  extension. The daemon prefers it when both exist. [mug] `src/LoginIPCService.cpp`, `extension/`; [msad] `src/main.cpp:24-27`
- **`x-signin-ui-qt`**: a standalone Qt 6 window.
  - It opens `https://login.live.com/ppsecure/InlineLogin.srf?id=80604&...&Platform=Windows10&clientid=000000004424da1f`. [xs] `src/xloginwindow.cpp:27`
  - It sets Windows "CloudExperienceHost" `cxh-*` headers on requests to `login.live.com`. [xs] `include/xloginwindow.h:16-33`
  - On success it prints `user_email`, `user_id`, `user_token` and `user_server_data` to stdout. [xs] `src/main.cpp:10-17`
  - It also offers a manual mode where the user pastes the `oauth_token` and `user_id` cookies. [xs] `src/xloginwindow.cpp:166-227`
  - Its history is that of `playdl-signin-ui-qt` (the Google sign-in window) up to 2024-06-29, then one commit
    on 2026-11-09 titled "x-signin-ui-qt" (`git log` of [xs]).
  - Nothing at the commits read uses it: no match for `x-signin` in [man], [bmc], [mb], [cli], [bcli], [uim],
    [ui], or in `mcpelauncher-ui-manifest` `ng` head `2e9fdafd` and `mcpelauncher-ui-qt` `qt6` head
    `3f955bf59e72311b8709b0b96567bd7c86682190`.

## Licence files (recorded for S-5; subject to ADR-005)

| Component | Licence file at the commit read | Source |
|---|---|---|
| `mcpelauncher-webview` | None at [wv] or [bwv] (tree has only `CMakeLists.txt` and `src/`) | `git ls-files` of [wv], [bwv] |
| `mcpelauncher-client` | None in the repo at [cli] or client `master` `61d957ec`; the manifest that builds it is GPL-3.0 | [man] `LICENSE` |
| `msa-daemon` | MIT | [msad] `LICENSE` |
| `msa` | MIT | [msa] `LICENSE` |
| `msa-daemon-client` | MIT | [mdc] `LICENSE` |
| `simple-ipc` | MIT | [ipc] `LICENSE` |
| `daemon-utils` | MIT | [du] `LICENSE` |
| `file-util` | Unlicense (public-domain dedication) | [fu] `LICENSE` |
| `msa-ui-qt` | GPL-3.0 | [muq] `LICENSE` |
| `msa-ui-gtk` | GPL-3.0 | [mug] `LICENSE` |
| `x-signin-ui-qt` | `LICENSE` is GPL-3.0; `LICENSE.org` is MIT (MrARM, 2018) | [xs] `LICENSE`, `LICENSE.org` |
| `msa-manifest` | None | `ls` of [msam] |

## Docs that differ from source

- The upstream docs do not agree on when MSA stopped being used:
  - [docs] `src/source_build/msa.md:5` says MSA is "Not used for Xbox live in Minecraft 1.16.40+".
  - [msam] `README.md:3,7` says 1.16.1x and earlier, with 1.16.20+ handled by XAL in the game.
  - The client's own comments put the XAL `WebView` class at 1.16.20-210. [cli] `src/jni/jni_support.cpp:106`
  - This page follows the source.
- [docs] `src/source_build/intro.md:14-15` says you "will want to build MSA for Xbox Live support ... Without it
  the game will not support signing in". The XAL path never uses MSA (see "Which mechanism").
- [docs] `src/troubleshooting/index.md:114-118` tells users missing the daemon to install `msa-daemon msa-ui-qt`.
  It does not mention `mcpelauncher-webview`, which is what modern versions need.
- The upstream manifest's README marks Xbox login on 1.13.0-1.16.1x as not working ("It is working in previous
  Versions of this Launcher"). [man] `README.md:38`
