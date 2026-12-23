---
id: T-130
title: Check a new game version's files against the engine with one script
milestone: M1
area: infra
status: done
depends_on: [T-156]
e2e: false
paths:
  - scripts/check-release.sh
  - docs/upstream/new-release.md
---

## Goal
`scripts/check-release.sh <version folder> <launch-files folder>` names what in a new game version the engine or its launch files do not
cover, without starting the game.

## Acceptance
- [ ] It reports, one line each with OK or the missing names: the symbols `libminecraftpe.so` imports from PlayFab
      that the PlayFab build in launch-files does not export; those it imports from `libmaesdk.so` that the substitute
      does not export; the game functions the engine replaces by name that the version no longer has.
- [ ] On 1.26.71.1 it exits 0 (output pasted).
- [ ] On 1.21.72.01, or on a copy of the launch files with one swapped for another library, it exits 1 naming the
      missing symbols (output pasted).
- [ ] docs/upstream/new-release.md uses it for those steps.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Java methods the game calls that the client lacks: they show only in a run's trace (ADR-013). A step in the gate,
  which has no game files. Downloading a version.

## Context
- ADR-013 follow-up 7 and "What breaks per release"; ADR-011 for the PlayFab export set; T-156's new-release.md.
- The script only reads: it takes the version folder and the launch-files folder as arguments, changes neither, and
  prints symbol names only. Nothing from them goes into the repo (hard rule 1).
- Xcode's `xcrun nm` and `xcrun objdump` read these libraries (T-156). new-release.md step 4 has tested commands for
  each check and what a good answer is on 1.26.71.1: reuse them.
- Step 4a (a protected library) and 4e (system functions the engine lacks) stop a release too, so the script covers them
  as well. 4f compares two versions and stays on the page.

## Log

Build (Opus 5.6), review (Fable 5.2): the first script met the Acceptance but gave four wrong OKs and could run a command from a crafted library; both closed, PASS on the second round. 1.26.71.1 passes; 1.21.72.01 and a real new version were not tried.
