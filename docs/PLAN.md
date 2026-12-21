# bmac plan

The project plan that every agent can read. Process rules live here; per-task state lives in
docs/tasks/ and docs/STATUS.md.

## What we are building

- A Mac-only (Apple silicon, arm64) launcher for Minecraft Bedrock.
- Engine: the open-source mcpelauncher core (C++). It loads the Android build of the game into a native
  process. We fork it (repo `Riftal-Games/bmac-core`) and build it. We do not rewrite it.
- Launcher: this repo. Tauri 2 (Rust backend, React UI). Manages game versions, profiles and sign-in,
  and starts the core as a child process.

### Facts checked on 17 Dec 2026

| Fact | Source |
|---|---|
| Upstream lists macOS arm64 as experimental, game 1.19.70 to 1.21.73 | github.com/minecraft-linux/mcpelauncher-manifest (README) |
| Upstream paused macOS updates because newer game versions need OpenGL ES 3.1 | same README |
| ANGLE's Metal backend exposes only ES 3.0. Game 1.26.10+ needs 3.1 | github.com/bedrock-mc/mcpelauncher-manifest/releases/tag/client-v0.1.3 |
| ANGLE on Vulkan through MoltenVK gives ES 3.1 on M-series. Verified with game 1.26.60.4 on an M1 Max | github.com/minecraft-linux/mcpelauncher-client/pull/158 |
| Upstream macOS build deps: `brew install cmake libpng openssl@1.1 qt@5`. Upstream builds Xbox sign-in (MSA) separately; bmac ships its own sign-in window (M4) | mcpelauncher.readthedocs.io/en/latest/source_build/ |
| The user must own the game on Google Play and sign in with their own Google account | github.com/minecraft-linux/macos-builder (release notes) |
| macOS data dir used by upstream: `~/Library/Application Support/mcpelauncher` | minecraft-linux.github.io |
| Tauri sidecar binaries need a `-aarch64-apple-darwin` suffix under `src-tauri/binaries/` | v2.tauri.app/develop/sidecar |
| Tauri E2E on macOS works through the embedded WebDriver plugin | v2.tauri.app/develop/tests/webdriver |

Not verified: the bedrock-mc fork's README. Spike S-1 covers it. Upstream build docs may be dated.

### Setup findings (bootstrap, 17 Dec 2026)

- Tauri is held at 2.12.7: Tauri 2.13 needs gtk 0.19, and `tauri-plugin-wdio-webdriver` 1.x needs
  gtk 0.18 (the 2.x plugin that matches Tauri 2.13 is still a prerelease). Cargo resolves gtk for
  every target, so the clash breaks macOS builds too.
- The WebdriverIO plugins are behind the `e2e` cargo feature, not `cfg(debug_assertions)`: Cargo
  ignores `debug_assertions` in `[target.'cfg(...)'.dependencies]`.
- TypeScript is held at 6.0.x: typescript-eslint 8 supports `<6.1`.
- `@wdio/tauri-service` 1.5.1 runs on WebdriverIO 9, not 10.

### CI

- Pushes to main run on a self-hosted Mac runner (labels `self-hosted, macOS, ARM64, bmac`), installed in
  `/Users/Shared/bmac-runner` as a login service. Pull requests run on GitHub's hosted `macos-26`.
- The security control is on the runner, not in `ci.yml` (a pull request runs its own copy of the workflow):
  a job-started hook (`ACTIONS_RUNNER_HOOK_JOB_STARTED` in the runner's launchd plist) fails any job that is not
  a push to main of this repo before its first step. The repo also requires approval for outside contributors'
  workflows. The org is on GitHub Free, so runner groups pinned to a workflow ref are not available.
- Job logs are public. The workflow points HOME at the runner's own `home/` folder (links to the Rust toolchain
  only), so the owner's home path, git config and credentials stay out of the job.
- CI's E2E uses WebDriver port 4455 (`BMAC_WDIO_PORT`); local runs use 4445, so both can run at once.
- A CI run opens the app window on the runner's desktop during E2E, and runs only while that user is logged in.
- CI never has `BMAC_SIGN_IDENTITY`, so `scripts/sign-dev.sh` prints SKIP there and builds stay ad-hoc signed.

### Dev build signing

- macOS ties Keychain access to a binary's designated requirement. An ad-hoc signature's requirement is the
  binary's hash, so every rebuild asks for Keychain access again.
- With `BMAC_SIGN_IDENTITY` set (in `.env.local`, to a codesigning identity on this Mac), `scripts/sign-dev.sh`
  signs dev builds with that identity and a fixed identifier: `games.riftal.bmac` for the app,
  `games.riftal.bmac.cli` for the CLI. The requirement then stays the same across rebuilds. The line in
  `.env.local` takes the identity's SHA-1 hash or full name from `security find-identity -v -p codesigning`:
  `BMAC_SIGN_IDENTITY=<sha1-or-identity-name>`. Leave it unset to skip signing.
- `just dev` signs each build through a cargo runner, the E2E build (`pnpm -C e2e test`) signs after building, and
  `just bmac <args>` builds, signs and runs the CLI. `just` loads `.env.local`; a plain `pnpm` run needs the
  variable exported in the shell.
- `just dev` needs a checkout path without spaces, `"` or `$`: cargo splits the runner setting on whitespace.
- Dev signing only: no hardened runtime, entitlements, secure timestamp or notarization (ADR-005). The first
  signing may ask Nasir to let `codesign` use the key; agents never answer that prompt.

## Crate split

- `crates/launcher-core`: all logic. Versions, profiles, paths, process supervision, log parsing. No Tauri imports.
- `crates/launcher-cli`: binary `bmac`. Thin CLI over `launcher-core`. Agents use it to test real behaviour with no GUI.
- `src-tauri`: Tauri commands. Thin wrappers over `launcher-core`.

Rule: if logic cannot be reached from `bmac`, it is in the wrong crate.

## Two repos

- `Riftal-Games/bmac`: this launcher. Public.
- `Riftal-Games/bmac-core`: fork of the core, created once S-1 picks the base
  (`gh repo fork <base> --org Riftal-Games --fork-name bmac-core`). Public, GPL-3.0. Fork only the
  submodules we patch, into the same org. `scripts/fetch-core.sh` reads `core.lock` (repo + commit),
  builds once and caches in `~/Library/Caches/bmac/core/<commit>/`. Worktrees reuse the cache.

## How development runs

1. **Files carry the state.** Task files, `docs/STATUS.md` and ADRs are the memory. Every agent starts cold and reads them.
2. **Small tasks.** One area, one sitting, a handful of checks.
3. **Gates are scripts.** `scripts/gate.sh` runs format, lint, types, tests, build and E2E.
4. **Agents only where focus or fresh eyes help.** Roles below.
5. **Evidence over claims.** Reports include real command output. The reviewer re-runs the gate itself.
6. **One writer for project state.** Only the main session edits task status and `docs/STATUS.md`.

| Agent | Job | Can edit code |
|---|---|---|
| Main session (orchestrator) | Runs the loop, owns task status, merges | No (scripts only) |
| `planner` | Splits a milestone into task files | No (task files only) |
| `backend-builder` | Rust: `crates/`, `src-tauri/` | Yes |
| `ui-builder` | React: `ui/` | Yes |
| `core-builder` | C++ core fork, build scripts, graphics stack | Yes (core repo) |
| `reviewer` | Fresh-context check of one task's diff | No |
| `e2e-tester` | Drives the real app and the real launch path | `e2e/` only |

QA is the gate script, plus the reviewer, plus the E2E tester.

### Life of one task

```
planner -> task file (todo)
main: scripts/task-start.sh T-012        -> worktree .worktrees/T-012, branch task/T-012
main -> builder (task file + worktree)   -> code, tests, fast gate, commit, report
main -> reviewer (task file + worktree)  -> PASS or FAIL with file:line findings
   FAIL -> back to the same builder. Max 2 fix rounds, then mark blocked and ask Nasir
main -> e2e-tester (only if e2e: true)   -> spec, run, evidence
main: scripts/task-finish.sh T-012       -> rebase, full gate, squash merge, push, remove worktree
main: update task file + STATUS.md, commit
```

- Worktrees come from our own scripts, so builder, reviewer and E2E tester share one folder. Do not
  use `isolation: worktree` in agent frontmatter: it branches from the default branch, so a reviewer
  would not see the builder's changes.
- One task at a time by default. Two in parallel only when `area` differs and `paths` do not overlap.
- A task that depends on another starts only after the first is merged to `main`.

### Human checkpoints (stop and ask Nasir)

- End of every milestone: short demo notes, wait for go-ahead.
- Anything in the Hard rules, any sign-in, any signing or notarization step.
- Any license decision.
- A task blocked after 2 fix rounds.
- Anything that deletes data outside the repo.

## Milestones

Each milestone ends with something Nasir can run.

### M0. Bootstrap and spikes

Bootstrap is done. Five spikes, each ending in an ADR in `docs/decisions/`.

| id | area | Question | Output |
|---|---|---|---|
| S-1 | core | Which base: upstream main or the bedrock-mc fork? Build both on this Mac and start a 1.26.x game from the terminal | ADR-001: base, exact deps and cmake flags, where ANGLE and MoltenVK come from, measured result |
| S-2 | backend | How does upstream get and unpack the game, what folder layout and CLI flags does `mcpelauncher-client` expect | ADR-002 and `docs/upstream/client-cli.md` |
| S-3 | backend | How does Xbox sign-in (MSA daemon) work, and can we use it without the Qt UI | ADR-003 |
| S-4 | infra | Does WebdriverIO with the embedded provider drive our app on this Mac | ADR-004 and one passing spec |
| S-5 | docs | License boundary, bundling ANGLE and MoltenVK, signing and notarization needs | ADR-005, flagged for Nasir. Not legal advice |

Needed from Nasir for S-1: a game version on disk that he owns. Easiest: install the upstream macOS
launcher once, sign in to Google Play in it, download a version. It lands under
`~/Library/Application Support/mcpelauncher/`. Then set `BMAC_GAME_DIR` to that version folder in `.env.local`.

### M1. Walking skeleton

Done when: from a fresh clone, `just dev` opens the app, the user points it at an existing game
version folder, presses Play, the game window opens, logs stream into the app, and Stop ends the game.

Seed tasks (the planner refines them):

1. `fetch-core.sh` builds the pinned core and caches it (core)
2. Version registry: register and list a game folder, with validation (backend)
3. `bmac launch` with dry-run and real launch, process supervision, log capture (backend)
4. Tauri commands for list, launch, stop, log stream (backend)
5. Design tokens and app frame (ui)
6. Library screen with Play and Stop (ui)
7. Live log panel (ui)
8. Smoke launch wired into the full gate (infra)

`scripts/smoke-launch.sh` target behaviour: start the game through `bmac launch`, wait up to 90 s for
the log lines `Loaded Minecraft library` and an `OpenGL ES 3.1` version line, save a screenshot with
`screencapture`, stop the process. Exit non-zero on timeout.

### M2. Versions and profiles

Several versions side by side. Profiles with their own data folder, window size and graphics options.
Rename, duplicate, delete with confirmation.

### M3. Getting the game

Install flow per ADR-002. Start with importing a file the user already has. Add direct download from
the user's own Google Play account only if ADR-002 says it is sound. Progress, resume, checksum.

### M4. Accounts

Done in the game. Players sign in to Microsoft from the game's own menu; the game opens bmac's sign-in
window (`crates/signin-window`, installed as `mcpelauncher-webview` beside the client, ADR-003 option A).
Realms and partner servers work. The launcher shows no sign-in state of its own, and the game's XAL keeps
its tokens in files under the client's data folder, not the Keychain.

### M5. Design and quality pass

Full design pass on every screen. Crash and log viewer with a readable error summary. Settings.
Worlds and resource pack import. Keyboard navigation.

### M6. Distribution

Bundle the core, ANGLE and MoltenVK inside the app. Sign, notarize, DMG, auto-update. Needs an Apple
Developer ID.

## Decisions for Nasir

None of these block bootstrap.

1. Whether to ship signed public builds, or keep it source-only. It changes M6.
2. Launcher license. The repo is public, so decide early (ADR-005 gives the options).
3. Apple Developer ID for M6.
