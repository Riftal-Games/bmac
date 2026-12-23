---
id: T-156
title: Write down the steps for adding a new Minecraft release
milestone: M1
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/upstream/new-release.md
---

## Goal
docs/upstream/new-release.md lists, in order, what it takes to make bmac play a new Minecraft release.

## Acceptance
- [ ] It covers the mod's version bound and release, the PlayFab export set, the `libmaesdk.so` import set, the
      engine's hooked names, the Java methods the game calls, the recipe entry in
      crates/launcher-core/src/launch/recipe.rs, and the world-load check.
- [ ] Each step has its command and what a good answer looks like, or says that no command exists yet. Each step names
      the ADR or doc it comes from.
- [ ] It says which steps only Nasir can do (the Google download, a beta enrolment).
- [ ] The commands that need only 1.26.71.1's files were run on a copy of them (output pasted in the report), and
      `git diff --stat main...HEAD` lists only this page.

## Out of scope
- Which upstream commits to take (S-17). A script for the file checks (T-130). Any 1.27 file.

## Context
- Sources: ADR-011, ADR-012 "What to recheck per release", ADR-013 "What breaks per release", compat-mod.md,
  latest-release-run.md, ADR-015, ADR-016.
- The compatibility mod's upstream has a tag `v27.0.22` at `72ea6fd` (compat-mod.md). bmac's own mod stops at
  1.26.71.1 by Nasir's decision, so its bound moves only once a release is checked.
- The page holds symbol and method names only, nothing copied out of a game file (hard rule 1).
- The page also lists two checks from later findings: ADR-019's proofs A and B (which log lines name damaged game
  files), and that the start-up fault still arrives as SIGSEGV, since the engine's repair runs for that signal only
  (ADR-017).

## Log

Build (Opus 5.6), review (Fable 5.2): PASS, then PASS again after a second commit that corrected the system function check and keeps every step from 3 on away from the real data folder. The main session then moved the work folder from /tmp to the home folder and added how to resume; its first block was tried in zsh and bash. Steps that launch a new version are untested until 1.27 is out.
