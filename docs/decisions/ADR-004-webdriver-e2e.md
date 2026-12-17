# ADR-004: E2E tests drive the real app through WebdriverIO's embedded WebDriver

Status: accepted
Date: 2026-12-17
Spike: S-4

Every claim cites a file in this repo (`path:line`), a command whose output is pasted here, or a URL with
the date it was read. Local paths in pasted output are replaced with `<worktree>`, and user names with `<user>`.
Upstream pages and registries were read on 2026-12-17.

## Context

The status is accepted because this ADR records a setup already in use on main since bootstrap.

bmac needs E2E tests that open the real Tauri app on Apple silicon, read the UI and call the Rust
backend through IPC. They run locally, for agents, and in CI. Bootstrap set this up and one spec passes
(`e2e/specs/app-version.e2e.ts:15-33`). The setup has pins that look arbitrary and limits that are easy to
rediscover the slow way. This ADR records both.

Tauri's guide says `tauri-driver` supports only Windows and Linux on desktop, "as macOS has no WKWebView
driver tool available". On macOS the supported route is WebdriverIO with `@wdio/tauri-service`, whose embedded
WebDriver server runs inside the app ("this is how macOS is supported").
Source: https://v2.tauri.app/develop/tests/webdriver/ (read 2026-12-17); also `docs/PLAN.md:26`.

## Options

| Option | Result |
|---|---|
| A. WebdriverIO 9 + `@wdio/tauri-service` 1.5.1, `driverProvider: "embedded"`, plugins 1.5.1 in the app, Tauri 2.12.7 | Chosen. Passes locally and in CI (output below). |
| B. Same, on Tauri 2.13 with plugins `2.0.0-next.x` | Not used: the matching plugins are prereleases only (see "Pins"). |
| C. `tauri-driver` with a native WebDriver | Not available on macOS (Tauri guide above). |
| C2. CrabNebula's fork of `tauri-driver` | Not tried. The Tauri guide (https://v2.tauri.app/develop/tests/webdriver/, read 2026-12-17) offers "CrabNebula's cross-platform fork of tauri-driver on all platforms (a paid API key is required for macOS)". |
| D. Drive the Vite dev server in a browser | Not tried: it would not load the Rust backend or Tauri IPC, which the second spec exercises (`e2e/specs/app-version.e2e.ts:22-32`). |

### How option A is wired

- Test runner: `e2e/wdio.conf.ts:8-28`. One worker, capability `browserName: "tauri"` (`:12`), service
  `tauri` with `driverProvider: "embedded"` and `appBinaryPath` `target/debug/bmac-app` (`:14-22`).
- WebDriver port: `embeddedPort: Number(process.env.BMAC_WDIO_PORT ?? 4445)` (`e2e/wdio.conf.ts:20`). CI sets
  `BMAC_WDIO_PORT: "4455"` (`.github/workflows/ci.yml:19-21`), so a CI job and a local run on the same Mac do not
  collide (`docs/PLAN.md:50`). During the local run for this spike the app listened on 4445:

  ```
  $ lsof -nP -iTCP:4445 -sTCP:LISTEN
  COMMAND    PID  USER   FD   TYPE             DEVICE SIZE/OFF NODE NAME
  bmac-app 36034 <user>    7u  IPv4 0xe4835a07c95e31e4      0t0  TCP 127.0.0.1:4445 (LISTEN)
  ```

  The CI log of run 50034400130 shows `BMAC_WDIO_PORT: 4455` in the environment of the `scripts/gate.sh full` step.
- App side, Rust: `tauri-plugin-wdio` and `tauri-plugin-wdio-webdriver` are registered only under
  `#[cfg(feature = "e2e")]`, and their permissions are added as a runtime capability
  (`src-tauri/src/lib.rs:11-21`, `src-tauri/capabilities-e2e/wdio.json`), so `src-tauri/capabilities/` never
  grants them.
- App side, JS: the `@wdio/tauri-plugin` bridge is imported only when `VITE_BMAC_E2E=1` (`ui/src/main.tsx:7-10`).

### Pins

Versions in use, from the manifests and lockfiles in this worktree:

| Package | Version | Where pinned | Resolved |
|---|---|---|---|
| `tauri` | `=2.12.7` | `src-tauri/Cargo.toml:19` | `Cargo.lock:3695-3696` |
| `tauri-build` | `=2.7.6` | `src-tauri/Cargo.toml:15` | `Cargo.lock:3746-3747` |
| `tauri-plugin-wdio` | `1.5.1` | `src-tauri/Cargo.toml:20` | `Cargo.lock:3826-3827` |
| `tauri-plugin-wdio-webdriver` | `1.5.1` | `src-tauri/Cargo.toml:21` | `Cargo.lock:3842-3843` |
| `gtk` (Linux only, pulled by the above) | `0.18.2` | transitive | `Cargo.lock:1443-1444` |
| `@tauri-apps/cli` | `2.12.6` | `package.json:12` | |
| `@tauri-apps/api` | `2.12.5` | `ui/package.json:14` | |
| `@wdio/tauri-plugin` | `1.5.1` | `ui/package.json:31` | |
| `@wdio/cli`, `@wdio/globals`, `@wdio/local-runner`, `@wdio/mocha-framework`, `@wdio/spec-reporter` | `9.33.1` | `e2e/package.json:13-17` | |
| `@wdio/tauri-service` | `1.5.1` | `e2e/package.json:18` | bundles its own `@wdio/globals 9.31.3` (below) |
| `webdriverio` | `9.33.1` | `e2e/package.json:20` | |
| `typescript` | `6.0.3` | `e2e/package.json:19`, `ui/package.json:38` | |
| `typescript-eslint` | `8.76.0` | `ui/package.json:39` | |

```
$ pnpm -C e2e list --depth 1 webdriverio @wdio/globals
@wdio/cli 9.33.1
├── @wdio/globals 9.33.1
└── webdriverio 9.33.1
@wdio/globals 9.33.1
└── webdriverio 9.33.1 peer
@wdio/tauri-service 1.5.1
├── @wdio/globals 9.31.3
└── webdriverio 9.33.1 peer
webdriverio 9.33.1
```

**Tauri held at 2.12.7 (gtk 0.18 vs 0.19).** Tauri 2.13 depends on gtk 0.19 and the 1.x WebDriver plugin on
gtk 0.18. Both are Linux-only target dependencies, but Cargo resolves dependencies for every target, so the two
gtk majors clash in `Cargo.lock` and the macOS build fails too (`docs/PLAN.md:32-34`,
`src-tauri/Cargo.toml:13-14`). Evidence from the published manifests:

```
# tauri 2.13.1, Cargo.toml (crates.io)
[target.'cfg(any(target_os = "linux", target_os = "dragonfly", ...))'.dependencies.gtk]
version = "0.19"

# tauri-plugin-wdio-webdriver 1.5.1, Cargo.toml (crates.io)
[target.'cfg(target_os = "linux")'.dependencies.gtk]
version = "0.18"

# tauri-plugin-wdio-webdriver 2.0.0-next.1, Cargo.toml (crates.io)
[dependencies.tauri]
version = "2.13.0"
[target.'cfg(target_os = "linux")'.dependencies.gtk]
version = "0.19"
```

```
$ cargo info tauri-plugin-wdio-webdriver
version: 1.5.1 (latest 2.0.0-next.1)
repository: https://github.com/webdriverio/desktop-mobile
$ cargo info tauri-plugin-wdio
version: 1.5.1 (latest 2.0.0-next.1)
```

So the plugin that fits Tauri 2.13 exists only as a prerelease.
`cargo tree -p bmac-app --features e2e -i gtk@0.18.2 --target all -e normal` lists `tauri v2.12.7` and
`tauri-plugin-wdio-webdriver v1.5.1` as direct dependents of `gtk v0.18.2`. Tauri, tauri-build and both plugins move together
(`src-tauri/Cargo.toml:13-14`).
Upstream: https://crates.io/crates/tauri/2.13.1, https://crates.io/crates/tauri-plugin-wdio-webdriver,
https://github.com/webdriverio/desktop-mobile (all read 2026-12-17).

**`@wdio/tauri-service` 1.5.1 means WebdriverIO 9.** Its only peer dependency is `webdriverio ^9.0.0`. The 2.x
line, which also accepts WebdriverIO 10, is still on the `next` tag:

```
$ npm view @wdio/tauri-service@1.5.1 peerDependencies --json
{ "webdriverio": "^9.0.0" }
$ npm view @wdio/tauri-service dist-tags --json
{ "latest": "1.5.1", "next": "2.0.0-next.2" }
$ npm view @wdio/tauri-service@next peerDependencies --json
{ "@wdio/types": "^9.33.0 || ^10.2.0", "webdriverio": "^9.33.0 || ^10.2.0" }
$ npm view webdriverio dist-tags --json   (excerpt)
"latest": "10.2.0", "v9": "9.33.1"
```

Upstream: https://www.npmjs.com/package/@wdio/tauri-service (read 2026-12-17); `docs/PLAN.md:38`.

**TypeScript held at 6.0.x for typescript-eslint.** typescript-eslint 8.76.0 declares
`"typescript": ">=4.8.4 <6.1.0"`, and its docs say "The version range of TypeScript currently supported is
>=4.8.4 <6.1.0". npm `latest` for TypeScript is 7.0.2, so an unpinned install would break `pnpm -C ui lint`.
The same 6.0.3 is used in `e2e/` so one compiler version runs everywhere.

```
$ npm view typescript-eslint@latest peerDependencies --json
{ "eslint": "^8.57.0 || ^9.0.0 || ^10.0.0", "typescript": ">=4.8.4 <6.1.0" }
$ npm view typescript dist-tags --json   (excerpt)
"latest": "7.0.2"
```

Upstream: https://typescript-eslint.io/users/dependency-versions/ (read 2026-12-17); `docs/PLAN.md:37`.

### The `e2e` cargo feature

`e2e = ["dep:tauri-plugin-wdio", "dep:tauri-plugin-wdio-webdriver"]`, with both plugins `optional = true`
(`src-tauri/Cargo.toml:20-21,25-27`).

Why a feature and not `cfg(debug_assertions)`: Cargo does not evaluate `debug_assertions` in
`[target.'cfg(...)'.dependencies]`. The Cargo reference says of `cfg(debug_assertions)`, `cfg(test)` and
`cfg(proc_macro)` in that position: "These values will not work as expected and will always have the default
value returned by rustc --print=cfg". A debug-only dependency would therefore either always or never be pulled
in, regardless of profile. A feature is explicit, off by default, and its code can still be linted: the gate
runs clippy with `--all-features` (`scripts/gate.sh:10-11`).
Upstream: https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html (read 2026-12-17);
`docs/PLAN.md:35-36`.

Without the feature the plugins are not in the dependency graph:

```
$ cargo tree -p bmac-app -e normal --depth 1 | grep -c wdio
0
$ cargo tree -p bmac-app -e normal --depth 1 --features e2e | grep wdio
├── tauri-plugin-wdio v1.5.1
└── tauri-plugin-wdio-webdriver v1.5.1
```

How `pnpm -C e2e test` builds the app (`e2e/package.json:6-8`):

1. `test` runs `pnpm run build-app && wdio run wdio.conf.ts`. `test:only` skips the build and reuses the last binary.
2. `build-app` runs, from the repo root, `VITE_BMAC_E2E=1 pnpm tauri build --debug --no-bundle --features e2e`.
   `tauri build` runs `beforeBuildCommand` (`pnpm -C ui build`, `src-tauri/tauri.conf.json:8`) with
   `VITE_BMAC_E2E=1` in the environment, so Vite bundles the `@wdio/tauri-plugin` bridge (`ui/src/main.tsx:7-10`),
   and embeds `ui/dist` (`src-tauri/tauri.conf.json:9`). No dev server is needed. `--debug` keeps the debug
   profile, `--no-bundle` skips the `.app`/DMG, `--features e2e` turns the plugins on.
3. The result is `target/debug/bmac-app`, which `e2e/wdio.conf.ts:18` launches.

Because a normal `just dev` or release build has neither the feature nor `VITE_BMAC_E2E`, run `test` (not
`test:only`) after any app change, or the specs run against a stale binary.

### Local run of `pnpm -C e2e test` (this worktree, 2026-12-17)

Exit code 0. The app build reported `Finished dev profile [unoptimized + debuginfo] target(s) in 46.53s`;
wall time for the whole command was 56.3 s (`pnpm -C e2e test  37.01s user 10.17s system 83% cpu 56.281 total`).
Last 20 lines:

```
Execution of 1 workers started at 2026-12-17T10:51:49.870Z

[0-0] RUNNING in undefined - file://<worktree>/e2e/specs/app-version.e2e.ts
[0-0] PASSED in undefined - file://<worktree>/e2e/specs/app-version.e2e.ts

 "spec" Reporter:
------------------------------------------------------------------
[webkit 605.1.15 macos #0-0] Running: webkit (v605.1.15) on macos
[webkit 605.1.15 macos #0-0] Session ID: fef58dc5-91c3-433c-938e-5dbc7e5eda72
[webkit 605.1.15 macos #0-0]
[webkit 605.1.15 macos #0-0] » specs/app-version.e2e.ts
[webkit 605.1.15 macos #0-0] app version
[webkit 605.1.15 macos #0-0]    ✓ shows the version from launcher-core
[webkit 605.1.15 macos #0-0]    ✓ rejects an unknown backend command
[webkit 605.1.15 macos #0-0]
[webkit 605.1.15 macos #0-0] 2 passing (26ms)


Spec Files:	 1 passed, 1 total (100% completed) in 00:00:00  
```

### Screenshots

`e2e/wdio.conf.ts:29-38` saves a PNG after every failed test (`FAILED-<title>.png`) and, with
`BMAC_SCREENSHOTS=1`, after every test, into `e2e/screenshots/` (gitignored, `.gitignore:13`).

```
$ BMAC_SCREENSHOTS=1 pnpm -C e2e test:only
[webkit 605.1.15 macos #0-0]    ✓ shows the version from launcher-core
[webkit 605.1.15 macos #0-0]    ✓ rejects an unknown backend command
[webkit 605.1.15 macos #0-0]
[webkit 605.1.15 macos #0-0] 2 passing (771ms)

Spec Files:	 1 passed, 1 total (100% completed) in 00:00:01

$ sips -g pixelWidth -g pixelHeight e2e/screenshots/*.png
<worktree>/e2e/screenshots/rejects-an-unknown-backend-command.png
  pixelWidth: 2200
  pixelHeight: 1440
<worktree>/e2e/screenshots/shows-the-version-from-launcher-core.png
  pixelWidth: 2200
  pixelHeight: 1440
```

**The blank 32 pt strip.** The window is configured at 1100 x 720 (`src-tauri/tauri.conf.json:17-18`). A
throwaway spec (run once with `wdio run wdio.conf.ts --spec ...`, then deleted, not committed) measured:

```
MEASURE page {"docClientHeight":688,"dpr":2,"footerBottom":688,"innerHeight":688,"innerWidth":1100,"outerHeight":0}
MEASURE windowRect {"height":720,"width":1100,"x":350,"y":126}
MEASURE tauri {"inner":{"height":1440,"type":"Physical","width":2200},"outer":{"height":1440,"type":"Physical","width":2200},"scale":2}
MEASURE screenshot 2200 1440
```

Scanning column x = 1100 of `shows-the-version-from-launcher-core.png` from y = 1290 down (Python/Pillow):

```
1290 (11, 17, 14, 255)    page background above the footer
1304 (43, 54, 48, 255)    footer top border
1306 (17, 24, 21, 255)    footer
1376 (11, 17, 14, 255)    strip, unchanged to y = 1439
distinct colours on row 1420: {(11, 17, 14, 255)}
```

What this shows:

- The WebDriver plugin's screenshot is `WKWebView.takeSnapshotWithConfiguration` with a default
  `WKSnapshotConfiguration` (`tauri-plugin-wdio-webdriver` 1.5.1, `src/platform/macos.rs:456-483`), i.e. the web
  view's bounds. Those bounds match Tauri's window size, 1100 x 720 pt (2200 x 1440 px at scale 2).
- The page's layout viewport is 32 pt shorter: `innerHeight` and `documentElement.clientHeight` are 688. The
  footer ends exactly there (`footerBottom == innerHeight == 688`), which matches the T-001 measurement
  (`docs/tasks/T-001-version-footer.md:39-41`).
- So the bottom 64 px (32 pt, y = 1376 to 1439) of every screenshot lie below the page and show only a flat
  colour, the same as the body background (`ui/src/styles/index.css:31-33`). It is not part of the UI and not a
  layout bug.
- 32 pt is the height of a standard macOS title bar, which is a plausible cause, but which AppKit or WebKit
  setting shortens the viewport was not traced, and whether a user sees the strip in the real window was not
  checked (that needs `screencapture`, below).

**Why WebDriver capture and not `screencapture`.** `screencapture` needs the macOS Screen Recording permission
for the process that calls it. Agent shells do not have it, so T-001 got no screenshot that way
(`docs/tasks/T-001-version-footer.md:32-33`; `e2e/wdio.conf.ts:29`). Granting it is a macOS privacy setting that
the machine's owner has to change. The WebDriver snapshot needs no permission, works on a CI runner, and contains only
the web view, never other windows or the desktop, which matters because CI logs and artifacts are public
(`docs/PLAN.md:48-49`). Apple documents the snapshot as an image "from the web view's contents"
(https://developer.apple.com/documentation/webkit/wkwebview/takesnapshot(with:completionhandler:)), and a default
`WKSnapshotConfiguration` as one that "captures everything in the view's bounds rectangle"
(https://developer.apple.com/documentation/webkit/wksnapshotconfiguration/rect), both read 2026-12-17.
This spike did not re-run `screencapture`, to avoid raising a permission prompt.

### CI

Routing (`.github/workflows/ci.yml:14-17`): pushes to main run on the self-hosted Mac runner (labels
`self-hosted, macOS, ARM64, bmac`), pull requests on GitHub's hosted `macos-26`. The control is a job-started
hook on the runner that refuses anything but a push to main of this repo; `ci.yml` only routes
(`docs/PLAN.md:42-47`). Both run `pnpm install --frozen-lockfile` then `scripts/gate.sh full` (`ci.yml:59-60`), and
the full gate runs `pnpm -C e2e test` (`scripts/gate.sh:17-20`).

```
$ gh run list -R Riftal-Games/bmac --workflow ci --branch main --limit 3
in_progress		Close S-5, start S-4, keep the guard within one command of a chain	ci	main	push	50035318694	1m13s	2026-12-17T10:49:01Z
completed	cancelled	Lay out license, bundling and signing options for <user> (ADR-005) (S-5)	ci	main	push	50035175340	1m0s	2026-12-17T10:48:10Z
completed	success	Close S-2, start S-3	ci	main	push	50034400130	2m31s	2026-12-17T10:43:45Z
```

The cancelled runs were superseded by a newer push (`concurrency: cancel-in-progress: true`, `ci.yml:8-10`).
`gh run list -R Riftal-Games/bmac --event pull_request -L 5` returned no runs, so there is no pull request run on
`macos-26` since the routing change. The last run on hosted `macos-26` is the push of 7ff3deb, from before the
self-hosted runner, when `ci.yml` had `runs-on: macos-26` (`git show 7ff3deb:.github/workflows/ci.yml`, line 14).
Its log reports `Image: macos-26-arm64`, `Version: 20261215.0569.1`.

E2E duration, from the timestamps in `gh run view <id> --log` (start: `> bmac-e2e@ test`, end: `Spec Files:`):

| Run | Runner | `pnpm -C e2e test` | of which app build | specs | `gate.sh full` step | job (`startedAt` to `completedAt`) |
|---|---|---|---|---|---|---|
| 50027862317 (7ff3deb) | hosted `macos-26`, cold sccache + rust-cache | 10:12:47.5 to 10:15:34.8, 2 min 47 s | `Finished ... in 2m 29s` | `in 00:00:03` | 7 min 33 s | 10:07:30 to 10:16:35, 9 min 05 s |
| 50034400130 (4b70dc5) | self-hosted Mac | 10:45:23.8 to 10:46:02.9, 39 s | `Finished ... in 32.76s` | `in 00:00:00` | 1 min 11 s | 10:44:01 to 10:46:15, 2 min 14 s |

Both logs end the same way:

```
Spec Files:	 1 passed, 1 total (100% completed) in 00:00:03
SKIP smoke-launch: BMAC_GAME_DIR not set
GATE full PASS
```

(the first line reads `in 00:00:00` in 50034400130). The app build dominates E2E time; the specs take seconds.

What the full gate skips: `scripts/smoke-launch.sh` runs only when `BMAC_GAME_DIR` is set
(`scripts/gate.sh:21-25`). CI never sets it (`ci.yml`), so every CI run prints
`SKIP smoke-launch: BMAC_GAME_DIR not set` and no game launch is tested in CI. Even when set, the script
skips until `bmac launch` exists in M1 (`scripts/smoke-launch.sh:3,7-10`). Game files are never in the repo
(`CLAUDE.md`, Hard rule 1), so a CI job has none to point it at.

## Decision

Keep option A as the only E2E harness for the launcher UI:

- WebdriverIO 9.33.1 with `@wdio/tauri-service` 1.5.1 and the embedded WebDriver provider, specs in `e2e/specs/`.
- Tauri 2.12.7 / tauri-build 2.7.6 with `tauri-plugin-wdio` and `tauri-plugin-wdio-webdriver` 1.5.1, behind the
  `e2e` cargo feature, plus the `@wdio/tauri-plugin` 1.5.1 bridge behind `VITE_BMAC_E2E=1`.
- TypeScript 6.0.x while typescript-eslint supports `<6.1.0`.
- WebDriver port 4445 locally, 4455 in CI via `BMAC_WDIO_PORT`.
- UI evidence is WebDriver screenshots (`BMAC_SCREENSHOTS=1`), not `screencapture`.

## Consequences

- Easy: one command (`pnpm -C e2e test`) builds and tests the real app with its Rust backend and IPC, locally and
  in CI, with no Screen Recording permission. `browser.tauri.execute` reaches the Tauri API from specs
  (`e2e/specs/app-version.e2e.ts:23`).
- Release builds carry no WebDriver code: the plugins are optional dependencies and the JS bridge is imported
  only under `VITE_BMAC_E2E=1`. Never add `e2e` to default features.
- Screenshots are 2 x the window size and their bottom 32 pt (64 px) is blank. Crop or ignore that band when
  judging layout; check bottom alignment with in-page geometry (`innerHeight`, `getBoundingClientRect`), not
  pixels.
- Screenshots show only the web view: no title bar, menus or native dialogs. The game window is a separate
  process (M1), so the planned smoke-launch screenshot (`docs/PLAN.md:153-155`) uses `screencapture` and will
  need Screen Recording permission on whatever machine runs it. That is a human checkpoint.
- `test:only` runs against whatever `target/debug/bmac-app` was built last; after app changes use `test`.
- A CI run opens the app window on the runner's desktop and needs that user logged in (`docs/PLAN.md:51`).
- Hosted `macos-26` E2E costs about 3 minutes of build on a cold cache (run 50027862317); the self-hosted Mac
  about 40 s. No pull request run on `macos-26` has happened yet with the current `ci.yml`, so the hosted path
  under the current workflow is unmeasured.
- Tauri cannot move to 2.13+ alone; it is tied to the plugins.

**Trigger to revisit the pins:** a stable (non-prerelease) 2.x of `tauri-plugin-wdio`,
`tauri-plugin-wdio-webdriver`, `@wdio/tauri-plugin` and `@wdio/tauri-service`. Today the two crates and
`@wdio/tauri-plugin` are at `2.0.0-next.1`, and `@wdio/tauri-service` at `2.0.0-next.2`, all on `next`
(`cargo info`, `npm view <pkg> dist-tags`, 2026-12-17). When that ships, move Tauri, tauri-build and
all four plugins together (the 2.x crate needs tauri 2.13 and gtk 0.19), and consider WebdriverIO 10, which the
2.x service accepts. Separately, revisit TypeScript when typescript-eslint widens its range past `<6.1.0`.
Check with `cargo info tauri-plugin-wdio-webdriver` and `npm view @wdio/tauri-service dist-tags`.

Still to check: the cause of the 32 pt viewport shortfall, and whether it is visible in the real window.
