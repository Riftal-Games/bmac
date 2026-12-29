# Status
Milestone: M1 (Play button) done 2026-12-19; M3a (in-app Google Play download) running alongside
Last merged: T-167 (no focus ring after a mouse click, no jump after deleting the last version)
In progress: T-168 and T-169. T-120, merged; it waits on Nasir's drop of a real file from Finder.
Next: nothing planned; the features planned on 2026-12-23 are built.
Game launch: Play in the app starts 1.26.71.1 (bmac-core ng 04160fe); Stop and Cmd+Q save and quit
Waiting on Nasir (S-1):
- A game version on disk: decided 2026-12-17, Nasir downloads 1.21.72.01 through bmac itself at T-023 (not the upstream launcher); then BMAC_GAME_DIR points at it.
- bmac-core: decided 2026-12-17, the agent runs the fork (upstream mcpelauncher-manifest `ng` plus small patches).
- Screen Recording permission for the agent shell, or one screenshot of the running game taken by hand.
- Decided 2026-12-19 (Nasir): leave the personal email in the launcher repo's history (100 commits from 2026-12-18); commits use the global identity (the signing key's email), so GitHub shows them as verified (Nasir, 2026-12-21).
- Decided 2026-12-19 (Nasir): don't work on distribution (M6: signing, notarizing, DMG, auto-update) for now.
- Decided 2026-12-17: build in-app Google Play download now (milestone M3a, ahead of M1). Nasir accepts the account and terms risk described in ADR-002. Google's terms prompt is shown to the user, never accepted silently.

## Task list
| id | title | area | status |
|---|---|---|---|
| S-15 | Lay out how the files 1.26.71.1 needs beyond the engine reach a player's Mac (ADR-015) | docs | done |
| T-055 | Start a profile's game from the CLI with bmac launch | backend | done |
| T-056 | Stop a game bmac started | backend | done |
| T-057 | Capture each game's output in a log file bmac follows | backend | done |
| T-058 | One running game at a time; `bmac stop` | backend | done |
| T-059 | Report whether a profile's game can start | backend | done |
| T-060 | List 1.26.71.1 among the versions that run | backend | done |
| T-061 | Stand-in game client for tests (debug builds) | backend | done |
| T-062 | Tauri command: launch check | backend | done |
| T-063 | Tauri commands: start and stop the game | backend | done |
| T-064 | Typed UI wrappers for the game commands | ui | done |
| T-065 | Play starts the profile's game, Stop while it runs | ui | done |
| T-066 | Running game's log behind Details | ui | done |
| T-067 | Smoke launch in the full gate | infra | done |
| T-071 | Make the game quit cleanly when bmac stops it | core | done |
| T-072 | Make Cmd+Q and the window's close button save the game | core | done |
| T-073 | List only versions bmac can launch | backend | done |
| T-074 | One launch sequence shared by the CLI and the app | backend | done |
| T-075 | Stop the claim-release tests flaking | backend | done |
| T-076 | Check the game again once a chosen version is saved | ui | done |
| T-100 | Save real world previews instead of solid magenta | core | done |
| T-121 | Pass stack arguments correctly in the other GL calls the game imports | core | done |
| T-122 | Keep Ctrl+C from killing the check on the running game | backend | done |
| T-123 | Keep the E2E app window drawing when it is covered or the Mac is busy | infra | done |
| T-124 | Stop launch tests from removing the scratch folder another test is creating in | backend | done |
| T-125 | Import a .mcaddon zipped with one folder around its packs | backend | done |
| T-126 | Keep the E2E download test from missing the "Other files" label | infra | done |
| T-127 | Keep the profile header readable in the smallest window | ui | done |
| T-068 | Play, log and Stop end to end with the stand-in client | infra | done |
| S-16 | Record what the graphics and PlayFab archives hold and which hosts serve them (ADR-016) | docs | done |
| T-070 | Drop the "can't be used" stopgap and give unwritable folders their own line | ui | done |
| T-077 | Copy mcpelauncher-updates into Riftal-Games with a bmac branch for 1.26.71.1 | core | done |
| T-078 | Build the compatibility mod reproducibly and publish it as a Riftal-Games release | core | done |
| T-079 | Refuse download redirects to hosts outside a caller's list | backend | done |
| T-080 | Fetch PlayFab 1.9.5 by hash with bmac launch-files fetch | backend | done |
| T-081 | Fetch the graphics set from upstream's mvk-angle.zip by hash | backend | done |
| T-082 | Fetch the compatibility mod from its Riftal-Games release and check it by hash | backend | done |
| T-083 | Read a byte range of a remote file under the download rules | backend | done |
| T-084 | Extract one entry of a remote zip by ranged reads | backend | done |
| T-085 | Keep the libmaesdk substitute in the launch-files folder instead of a version folder | backend | done |
| T-086 | Fetch 1.26.0.2's libmaesdk.so from its arm64 split by ranged reads | backend | done |
| T-087 | Fetch a recipe version's launch files as part of its download | backend | done |
| T-088 | Send launch-file progress through the app's download command | backend | done |
| T-089 | Offer Download when an installed version's launch files are missing | ui | done |
| T-090 | Show the launch files as one row in the download's progress | ui | done |
| T-091 | Check a recipe's launch files with the stand-in client when asked | backend | done |
| T-092 | Serve fixture launch files and 1.26.0.2's split from the E2E mock | infra | done |
| T-093 | Drive the launch files' download and Play end to end against the mock | infra | done |
| T-094 | Point the developer manual at bmac launch-files fetch | docs | done |
| T-095 | Make the restored-game poll test count only its own checks | ui | done |
| T-096 | Give the UI tests' waits room on a loaded machine | ui | done |
| T-097 | Treat a game process group left only with zombies as stopped | backend | done |
| T-098 | Send finished without path in the UI tests' download fixtures | ui | done |
| T-099 | Write the left-behind test's pid file only once its exit trap is set | backend | done |
| T-001 | Show the app version in a window footer (trial task) | ui | done |
| S-1 | Choose the engine base for bmac-core (ADR-001) | core | done (ADR-001 accepted) |
| S-13 | Find the libmaesdk that carries 1.26.71.1 to a loaded world (ADR-013) | core | done |
| S-12 | Load 1.26.71.1's own protected libraries and reach a loaded world (ADR-012) | core | done |
| S-11 | Get 1.26.71.1 to the main menu on bmac-core (ADR-010 options C, then D) | core | done |
| S-10 | Run the latest game release on bmac-core with OpenGL ES 3.1 (ADR-010) | core | done |
| S-9 | Find what makes the game call this Mac an unsupported device (ADR-009) | core | done |
| S-8 | Launch a downloaded game from the terminal with bmac-core (ADR-001) | core | done |
| S-2 | Record what mcpelauncher-client needs to start a game version (ADR-002) | backend | done |
| S-3 | Record how upstream Xbox sign-in works without the Qt UI (ADR-003) | backend | done (ADR-003 proposed, 3 questions for Nasir) |
| S-4 | Record the WebdriverIO embedded-provider setup (ADR-004) | infra | done (ADR-004 accepted) |
| S-5 | Lay out license, bundling and signing options for Nasir (ADR-005) | docs | done (ADR-005 proposed, 11 questions for Nasir) |

S-1 decisions (Nasir, 2026-12-17): base is upstream mcpelauncher-manifest `ng` plus small patches; fork
Riftal-Games/bmac-core created; ANGLE copied from the installed upstream app for the launch; game files come from
bmac's own download (T-023), so the launch moved to S-8.

M3a decisions (Nasir, 2026-12-17): no device ids sent to Google (like upstream); bundled CA roots for Google
requests (no download behind HTTPS-inspecting proxies); dev builds signed with Nasir's Apple Development identity
when BMAC_SIGN_IDENTITY is set (T-024); versions go in bmac's own Application Support folder; one Google sign-in
page load by an agent allowed for S-7 (no account, nothing typed); developer-only until ADR-005; test version 1.21.72.01; sign-in window times out after 10 minutes; if Google
blocks the window at T-023, stop and ask.

## M3a task list (planned 2026-12-17)
| id | title | area | status |
|---|---|---|---|
| S-6 | Choose crates and record the Play protocol for a Rust Google Play client (ADR-006) | docs | done (ADR-006) |
| S-7 | Record how a Tauri webview gets Google's oauth_token cookie (ADR-007) | docs | done (ADR-007) |
| T-002 | List upstream's arm64 game versions from the CLI | backend | done |
| T-003 | Show only game versions that run on this Mac by default | backend | done |
| T-004 | Expose the remote version list as a Tauri command | backend | done |
| T-005 | Show the downloadable game versions in the app | ui | done |
| T-006 | Read package and version from an APK's binary manifest | backend | done |
| T-007 | Extract base and split APKs into a game version folder | backend | done |
| T-008 | Download a file with progress, resume and integrity checks | backend | done |
| T-009 | Keep Google tokens only in the macOS Keychain | backend | done |
| T-010 | Exchange a Google sign-in token for a stored account token | backend | done |
| T-011 | Build the Android device profile bmac presents to Google Play | backend | done |
| T-012 | Check the device in with Google | backend | done |
| T-013 | Read whether Google Play asks for terms acceptance | backend | done |
| T-014 | Accept Google Play terms only after an explicit user step | backend | done |
| T-015 | Ask Google Play for the download plan of a game version | backend | done |
| T-016 | Download a game version from Google Play into a version folder | backend | done |
| T-017 | Sign in to Google in a bmac window | backend | done |
| T-018 | Drive the Google Play download from Tauri commands | backend | done |
| T-019 | Show the Google account state with sign-in and sign-out | ui | done |
| T-020 | Ask the user to accept Google Play's terms with an explicit click | ui | done |
| T-021 | Download a listed game version with progress | ui | done |
| T-022 | Test sign-in, terms and download end to end against a local mock Google | infra | done |
| T-023 | Record Nasir's manual Google Play download check | docs | done |
| T-027 | Remember the terms the user accepted, so Google's repeated terms don't block downloads | backend | done |
| T-028 | Keep the Google account in one Keychain item, so macOS asks at most once | backend | done |
| T-029 | Show one overall download bar and the current file, with the file list behind Details | ui | replaced by ADR-008 tasks |
| T-030 | Move the Google account into a corner avatar menu and cut screen text to what the user acts on | ui | replaced by ADR-008 tasks |
| T-024 | Sign dev builds with a local identity when one is configured | infra | done |
| T-025 | Run the release-only tests in the full gate | infra | done |
| T-026 | Move the shown-terms check and the version lookup into launcher-core | backend | done |

## Notes
- Bootstrap done 2026-12-17. `just gate-full` passes on main; the task loop ran end to end once (T-001).
- S-4 is mostly answered by bootstrap: WebdriverIO with the embedded provider drives the app on this Mac
  (`e2e/specs/app-version.e2e.ts`). It still needs ADR-004 to record versions and limits.
- Custom agents and skills in `.claude/` load when a Claude Code session starts. Start a new session before
  using `/run-task`, `/plan-milestone` or `/run-milestone`.

## M0 checkpoint (2026-12-17)
What works: bootstrap, the task loop (T-001), CI on the self-hosted Mac (pushes to main) and hosted macos-26 (PRs),
four of five spikes merged. Nothing launches the game yet; that is S-1, then M1.

How to try: `just gate-full` runs every check and an E2E test against the real app. `just dev` opens the app.

- 2026-12-18 (Nasir, by voice, to confirm in ADR-002): launching a downloaded version requires a signed-in Google
  account that owns the game. Gap found: the version list doesn't know which versions are installed, so a downloaded
  version still shows Download; the redesign shows installed versions with Play (needs a backend list of installed
  versions).

- 2026-12-18 Nasir: the running game shows "mcpelauncher-client" in the menu bar and the engine's debug strip in its window; T-049 (M1) fixes both: "bmac" in the menu bar, the profile's name as the window title (Nasir).

- 2026-12-18 Nasir: priority is the latest releases (1.26.x); older versions get no extra effort. M3b pauses after T-039 while S-10 runs.

Decisions waiting on Nasir, by ADR:
- S-1 (blocks M0): Screen Recording permission or a manual screenshot for launch evidence. (Game version and who
  forks bmac-core: decided 2026-12-17, see above.)
- ADR-002: Google Play download decided (M3a, risk accepted 2026-12-17). Still open: APK import without a licence
  check; sharing upstream's data folder.
- ADR-003: a manual sign-in so an agent can list the files XAL writes (Keychain-only tokens need a core patch);
  ship a bmac `mcpelauncher-webview` helper (A) or use the client's stdin/stdout mode (B).
- ADR-005: launcher licence; distribution (source-only, signed launcher, full app); Apple Developer account; FMOD;
  JIT entitlements; plus the other questions listed in the ADR. New crates since ADR-006 to include in the licence
  review: prost-derive (Apache-2.0), itertools and either (MIT OR Apache-2.0), all via T-011; signal-hook 0.4.6 and
  signal-hook-registry 1.4.9 (MIT OR Apache-2.0) via T-056; tauri-plugin-dialog (Apache-2.0 OR MIT) or rfd, and what it pulls in, via T-114.

Follow-ups logged: paths.rs has no release-only test that `BMAC_DATA_DIR` is ignored in release (T-025). bmac-core's .gitmodules uses relative URLs, so cloning the fork fails; fix in scripts/fetch-core.sh
(rewrite submodule URLs to minecraft-linux after init, keeping the fork identical to upstream) as M1's first task;
S-8 uses the manual steps in docs/upstream/core-build.md. docs/upstream/licenses.md misses x-signin-ui-qt's MIT LICENSE.org; ADR-005 predates ADR-002.

## M3b task list (planned 2026-12-18, ADR-008)
| id | title | area | status |
|---|---|---|---|
| T-031 | List the game versions installed in bmac's data folder | backend | done |
| T-032 | Lay out the developer screen as concept A's sidebar beside a main pane | ui | done |
| T-033 | Keep the launcher's profiles in a JSON file in the data folder | backend | done |
| T-034 | Move the Google account into an avatar menu in the sidebar's corner | ui | done |
| T-035 | Expose the profile store as Tauri commands | backend | done |
| T-036 | Report a download's total size and file count once Google's plan is known | backend | done |
| T-037 | Add typed UI wrappers for the installed versions and the profile commands | ui | done |
| T-038 | List the profiles in the sidebar and show the selected one's header | ui | done |
| T-039 | Pick a profile's game version from Installed and Available groups | ui | done |
| T-040 | Make the profile header's main action Download, Play or Sign in to play | ui | done |
| T-041 | Start downloads only from the profile header, removing the Get the game screen | ui | done |
| T-042 | Show one overall download bar with the current file, and no per-file list | ui | done |
| T-043 | Stop sending the version folder's path to the UI when a download finishes | backend | done |
| T-044 | Create a profile from the New profile sheet | ui | done |
| T-045 | Rename or delete a profile from its options menu | ui | done |
| T-046 | Show Worlds, Add-ons and Resource packs tabs with an empty state | ui | done |
| T-047 | Cut the remaining screen text to what the player acts on | ui | done |
| T-048 | Drive the profile library end to end against the mock | infra | done |

## M5 content task list (planned 2026-12-21)
Worlds, add-ons and resource packs in the profile's content tabs: list, icons, import (.mcworld, .mcpack,
.mcaddon), delete, drop to import. Questions for Nasir: add-ons listed without on/off switches (the game turns packs on
per world). Checked 2026-12-22: an imported pack shows
in the game.

| id | title | area | status |
|---|---|---|---|
| T-101 | List a profile's worlds with bmac content worlds | backend | done |
| T-102 | Expose a profile's world list as a Tauri command | backend | done |
| T-103 | List the selected profile's worlds in the Worlds tab | ui | done |
| T-104 | List a profile's installed packs with bmac content packs | backend | done |
| T-105 | Read a world's or a pack's icon with bmac content icon | backend | done |
| T-106 | Expose the content tabs' remaining reads as Tauri commands | backend | done |
| T-107 | Show each world's preview image in the Worlds list | ui | done |
| T-108 | List the selected profile's packs in the Add-ons and Resource packs tabs | ui | done |
| T-109 | Unpack an untrusted world or pack archive into a temp folder within limits | backend | done |
| T-110 | Import a .mcworld into a profile with bmac content import | backend | done |
| T-111 | Import a .mcpack into the pack folder its manifest names | backend | done |
| T-112 | Import every pack and world inside a .mcaddon | backend | done |
| T-113 | Delete a world or pack from a profile with bmac content delete | backend | done |
| T-114 | Import files the player picks in a native panel through a Tauri command | backend | done |
| T-115 | Expose deleting a world or pack as a Tauri command | backend | done |
| T-116 | Import files from an Import button beside the content tabs | ui | done |
| T-117 | Delete a world or pack from its row's menu after a confirmation | ui | done |
| T-118 | Drive content import end to end with the stand-in setup | infra | done |
| T-119 | Import files dropped on the window through a Tauri command | backend | done |
| T-120 | Import files dropped onto the window | ui | in_progress |

## Remaining features task list (planned 2026-12-23)
Checked 2026-12-23: 1.26.71.1 is the newest release; only the betas 1.27.0.20 and 1.27.0.22 are ahead of it.

Decided (Nasir, 2026-12-23):
- APK files import only after Google Play confirms the account may download that version (ADR-002). A version folder
  imports without a check.
- A duplicate copies the worlds, packs and game options, not the Xbox sign-in.
- Settings lists the installed versions, each with Delete.
- No 1.27 beta: wait for the release.
- Deleting a profile deletes its worlds too, after a clear warning (T-158, T-159).

Decided (Nasir, 2026-12-24):
- APK files import only with Minecraft's own signature (T-164). T-165 pins the certificate.
- Full screen stays with the green window button: T-140 to T-142 are dropped (ADR-018).
- The crash message waits: T-143 to T-145 are set aside (ADR-019).

### Ready for the next Minecraft version

| id | title | area | depends on | status |
|---|---|---|---|---|
| S-17 | Decide which upstream engine commits bmac takes before Minecraft 1.27 (ADR-017) | docs | - | done |
| T-128 | Take upstream's client commits that prepare for Minecraft 1.27 | core | S-17 | done |
| T-129 | Take upstream's launcher library commits that prepare for Minecraft 1.27 | core | S-17 | done |
| T-156 | Write down the steps for adding a new Minecraft release | docs | - | done |
| T-130 | Check a new game version's files against the engine with one script | infra | T-156 | done |

### Settings and profile options

| id | title | area | depends on | status |
|---|---|---|---|---|
| T-131 | Open a profile's game at the window size saved in the profile | backend | - | done |
| T-132 | Expose a profile's window size as a Tauri command | backend | T-131 | done |
| T-133 | Choose a profile's window size from its options menu | ui | T-132 | done |
| T-134 | Duplicate a profile's settings with bmac profiles duplicate | backend | T-131 | done |
| T-157 | Copy a profile's worlds, packs and game options into its duplicate | backend | T-134 | done |
| T-135 | Expose duplicating a profile as a Tauri command | backend | T-157 | done |
| T-136 | Duplicate a profile from its options menu | ui | T-135, T-133 | done |
| T-137 | Delete an installed game version with bmac versions delete | backend | - | done |
| T-160 | Remove what an interrupted version delete left behind | backend | T-137 | done |
| T-138 | Expose deleting an installed game version as a Tauri command | backend | T-137 | done |
| T-139 | Delete installed game versions from Settings | ui | T-138, T-160 | done |
| S-18 | Find which graphics options change 1.26.71.1 when bmac sets them (ADR-018) | docs | - | done |
| T-140 | Set a profile's graphics options with bmac profiles set-graphics | backend | S-18, T-131 | dropped |
| T-141 | Expose a profile's graphics options as Tauri commands | backend | T-140 | dropped |
| T-142 | Choose a profile's graphics options beside its window size | ui | T-141, T-133 | dropped |
| T-158 | Delete a profile's worlds and game data when asked to | backend | - | done |
| T-159 | Warn that deleting a profile deletes its worlds | ui | T-158, T-136, T-161 | done |
| T-161 | Look for the profile again after a launch or import has waited | backend | T-158 | done |
| T-162 | Keep E2E specs passing when another window comes to the front | infra | T-139 | done |
| T-163 | Treat a running record that disappears while it is read as no running game | backend | T-149 | done |

### Crash summary

| id | title | area | depends on | status |
|---|---|---|---|---|
| S-19 | Find which crash causes bmac can tell from a game's exit and log (ADR-019) | docs | - | done |
| T-143 | Name a crash's cause from the game's exit and log | backend | S-19 | later |
| T-144 | Send a crash's cause with the app's exited event | backend | T-143 | later |
| T-145 | Say why the game crashed in the profile header | ui | T-144 | later |

### Import a game file

| id | title | area | depends on | status |
|---|---|---|---|---|
| T-146 | Import a game version folder with bmac versions import | backend | - | done |
| T-147 | Import a game version folder picked in a native panel through a Tauri command | backend | T-146 | done |
| T-148 | Import a game version folder from Settings | ui | T-147, T-139 | done |
| T-149 | Import a game version from APK files with bmac versions import | backend | T-146 | done |
| T-150 | Import game APK files picked in a native panel through a Tauri command | backend | T-149, T-147 | done |
| T-164 | Import only APK files that carry Minecraft's own signature | backend | T-149, T-150 | done |
| T-165 | Accept APK files signed with Minecraft's certificate | backend | T-164 | done |
| T-166 | Refuse a second download of the same version | backend | - | done |
| T-151 | Import game APK files from Settings | ui | T-150, T-148, T-164, T-165 | done |

### Design and keyboard pass

| id | title | area | depends on | status |
|---|---|---|---|---|
| T-152 | Make the sidebar and profile header usable without a mouse | ui | T-133, T-136, T-139, T-148, T-159 | done |
| T-153 | Make the content tabs usable without a mouse | ui | T-152 | done |
| T-154 | Make the sheets and Settings usable without a mouse | ui | T-153 | done |
| T-155 | Drive the main flow end to end with the keyboard only | infra | T-154 | done |
| T-167 | No keyboard ring after a mouse click, no jump after deleting the last version | ui | T-154 | done |

### Playing from a script

| id | title | area | depends on | status |
|---|---|---|---|---|
| T-168 | Take keyboard and mouse input from a local socket when a launch asks for it | core | none | in_progress |
| T-169 | Pass an input socket to the game from bmac launch | backend | T-168 | in_progress |
