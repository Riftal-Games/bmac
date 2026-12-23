---
id: T-162
title: Keep E2E specs passing when another window comes to the front
milestone: M2
area: infra
status: done
depends_on: [T-139]
e2e: true
paths:
  - e2e/**
---

## Goal
An E2E run on a Mac that is in use does not fail because another window took the focus.

## Acceptance
- [ ] Reproduced first: a window blur while a spec has a menu open closes the menu and fails the spec. Output pasted.
- [ ] With the fix, the same blur leaves the menu open in the E2E run, in every spec and after a page reload and an app
      relaunch. One spec sends a blur and checks it.
- [ ] The app itself is unchanged: its menus still close when the player switches to another app.
- [ ] The whole suite passes three times in a row while a second app window takes the focus now and then.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- A window that another one covers completely, which macOS stops drawing (e2e/drawing.ts names that cause).

## Context
- Radix closes an open menu on the window's `blur` event (`@radix-ui/react-menu`), as Mac menus do. A listener for the
  capture phase on `window` that stops the event runs before Radix's own.
- Seen on 2026-12-24: content.e2e.ts, "keeps Delete off while an import runs", failed once in 9 runs, while a second
  E2E run was opening its windows on the same Mac. The GitHub runner shares a Mac too, and window-size.e2e.ts timed out
  there on an open menu.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS. Without the listener, a window blur fails three specs with '[role=menu] Expected: displayed, Received: not displayed'; with it the suite passed six times in a row while another window took the focus. Reload the page in a spec only through reloadPage in e2e/windowBlur.ts.
