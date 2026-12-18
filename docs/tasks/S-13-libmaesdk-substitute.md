---
id: S-13
title: Find the libmaesdk that carries 1.26.71.1 to a loaded world (ADR-013)
milestone: M1
area: core
status: done
depends_on: [S-12]
e2e: false
paths:
  - docs/decisions/ADR-013-libmaesdk-substitute.md
  - docs/upstream/libmaesdk-substitute.md
---

## Goal
S-12: 1.26.71.1's own protected libraries can't load on a Mac within the rules, so S-11's route stays: Microsoft's
public PlayFab plus a `libmaesdk.so` from another 1.26 release. 1.26.0.2's copy reaches the start screen, but
"Play Minecraft" (create first world) fails. Find out why, and find the release whose `libmaesdk.so` carries
1.26.71.1 to a loaded world.

## Acceptance
- [ ] The "Play Minecraft" failure with 1.26.0.2's libmaesdk explained from evidence (game log, webview/oreui
      messages, lldb), not assumed.
- [ ] Candidates: the 1.26 releases between 1.26.0.2 and 1.26.71.1 that Google Play serves, checked for a
      `libmaesdk.so` whose imports are all declared (no withheld fixups) and how close its exports are to
      1.26.71.1's. Record each version, size and result.
- [ ] The best candidate tried with 1.26.71.1: start screen, then a run left at the start screen for the main
      session to create a world (report the pid and stop).
- [ ] ADR-013: the chosen source per release, how to pick it automatically, what breaks per release, disk cost.
- [ ] `git diff --stat main...HEAD` lists only files in `paths`.

## Rules for this spike
- S-12's rules hold: never patch out, fake or skip a licence or integrity check's result. Every game file comes from
  bmac's download with Nasir's account (`bmac versions download`); check with `bmac versions check` first and
  download only the releases you need. Don't delete versions from bmac's folder; list what you added.
- No other downloads without asking the main session; no prebuilt third-party binaries; no sign-ins.
- Scratch only; prose, not code, in the docs. Screenshots via the main session (Deskward).

## Context
- ADR-010, ADR-011, ADR-012 and their upstream docs; S-10/S-11/S-12 scratch (up-fix build, mod build, PlayFab
  1.9.5, composed game dirs, logs). Issue 2007 puts withheld imports at 1.26.33.1 already.

## Log
- 2026-12-18 Nasir: the latest release is the top priority; do what it takes within the rules.

## Result
Merged 207c4f7 (2026-12-18). The world-start failure is not `libmaesdk.so`: three core gaps were found and fixed in
scratch (`getTotalSpace`, the `webrtc::` hook rename, the macOS condition-variable clock); with them the world is
written and its level opens. The game then times out joining its own world over NetherNet (Kelp,
InitialConnection-32) and the joining side never starts a connection. No candidate release was downloaded. ADR-013
proposes landing the three fixes as core tasks and a spike on the join; a decompiler for that spike is Nasir's call.
