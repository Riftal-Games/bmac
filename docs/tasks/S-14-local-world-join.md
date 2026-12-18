---
id: S-14
title: Find what stops 1.26.71.1 joining its own world, and get to a loaded world (ADR-014)
milestone: M1
area: core
status: done
depends_on: [S-13]
e2e: false
paths:
  - docs/decisions/ADR-014-local-world-join.md
  - docs/upstream/local-world-join.md
---

## Goal
S-13: with three scratch fixes (`getTotalSpace`, the `webrtc::` hook names, the macOS condition-variable clock),
1.26.71.1 creates a world and opens its level, then shows "Connection timed out" (Kelp, `InitialConnection-32`).
The joining side never asks NetherNet to connect. Find what it waits for, fix it in scratch, and get 1.26.71.1 to a
loaded world.

## Acceptance
- [ ] The code path from starting a local world to the joining side's first NetherNet (or RakNet) call read in a
      decompiler, and the condition it waits on named from evidence.
- [ ] That condition met in scratch, within the rules below, and a run left at the start screen for the main session
      to create a world (report the pid and stop). Repeat until a world loads or the blocker is shown to be the
      protection.
- [ ] If the decompiler route stalls: 1.26.0.2 whole with the three fixes, world created; if it loads, the first
      later release whose join fails (download only what the bisect needs; record each).
- [ ] ADR-014: the cause, the fix, what must land in bmac-core, and whether it holds for other 1.26 releases.
- [ ] `git diff --stat main...HEAD` lists only files in `paths`.

## Decompiler
Ghidra 12.1.4 is installed through Homebrew at `/opt/homebrew/opt/ghidra/libexec` (pinned), with JDK 21 at
`/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home`. REA is configured for it but needs a reconnect
before its tools see it; until then run Ghidra's `support/analyzeHeadless` directly (project and scripts in
scratch, `JAVA_HOME` set as above). `libminecraftpe.so` is large: analyse once, keep the project, and query it.

## Rules for this spike
- S-12's and S-13's rules hold: never patch out, fake or skip a licence or integrity check's result. If the wait
  turns out to be the protection (the encrypted data the core's fault repair zeroes), stop and report.
- Every game file comes from bmac's download with Nasir's account (`bmac versions download`); check with
  `bmac versions check` first. Don't delete versions; list what you added.
- No other downloads without asking the main session; no prebuilt third-party binaries; no sign-ins, no Microsoft
  account in the game.
- Scratch only; prose, not code, in the docs. Screenshots and in-game clicks via the main session (Deskward).

## Context
- ADR-013 and docs/upstream/libmaesdk-substitute.md ("What to try next", "Other defects seen"); S-13 scratch:
  builds `inst-k`, scratch diffs, `scripts/launch.sh`, the NetherNet log tracer, runs e2 to m4.

## Log
- 2026-12-18 Nasir: the latest release is the top priority; install Ghidra for this.

## Result
Merged 7a1f624 (2026-12-19). The game's HTTP responses went to the substitute PlayFab library's copy of
libHttpClient, because the client looked up the `Java_com_xbox_httpclient_*` entry points in load order. No request
completed, the game's anonymous PlayFab identity stayed "signing in", and the progress screen never started the step
that joins the local world, which timed out at 90 s. With the binding fixed in scratch, 1.26.71.1 loaded a survival
world (run d1, screenshot taken). Not the protection. Landing the four fixes in bmac-core is T-050.
