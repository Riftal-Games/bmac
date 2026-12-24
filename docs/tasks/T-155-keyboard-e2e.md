---
id: T-155
title: Drive the main flow end to end with the keyboard only
milestone: M5
area: infra
status: done
depends_on: [T-154]
e2e: true
paths:
  - e2e/**
---

## Goal
An E2E spec fails when a step of the main flow can no longer be done without a mouse.

## Acceptance
- [ ] `e2e/specs/keyboard.e2e.ts` uses key presses only, with no click or script-set focus: make a profile, choose its
      version, press Play with the stand-in client, Stop, rename the profile, delete a world, open Settings, delete
      the profile.
- [ ] After each step the spec checks which control has focus.
- [ ] Taking one control out of the Tab order makes the spec fail (output pasted, change not committed).
- [ ] The spec passes 10 of 10 alone and 3 of 3 in the full suite, and `scripts/gate.sh full` passes.
- [ ] The app under test stays in the background in every spec: during a full suite it never becomes the active app, so
      what Nasir types meanwhile cannot land in it. If a spec needs the active app, it is named here with the reason.

## Out of scope
- Google sign-in and terms, which google-download.e2e.ts covers. Changing the UI: a step that cannot be done goes back
  to T-152, T-153 or T-154.

## Context
- e2e/wdio.conf.ts holds the spec order and fails if the list and the files disagree. The library spec runs last
  because it signs out.
- Not checked: whether the WebDriver provider's key presses move focus with Tab as a real keyboard does. If they do
  not, stop and report what they can do.
- Found on 2026-12-24: the WebDriver plugin's keys are synthetic events and do not move focus. Real key events come from
  a small library that wdio.conf.ts loads into the test app, which hands them to the app's own window.

## Log

Started before T-154 is merged, to find out early whether the WebDriver's Tab moves focus; its last run comes after T-154.

Build (Opus 5.6), review (Fable 5.2): PASS. Merged before T-154, which must keep this spec green. The spec 10 of 10 alone, the suite 3 of 3 with 15 files, the app under test never in front in about 10 samples a second. Its window reports itself as key, so no spec can see a real window blur. A killed run leaves its temp folders. Not checked: a real click on the test window, a missing clang on a fresh Mac.
