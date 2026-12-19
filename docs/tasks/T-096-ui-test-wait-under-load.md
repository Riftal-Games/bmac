---
id: T-096
title: Give the UI tests' waits room on a loaded machine
milestone: M1
area: ui
status: done
depends_on: [T-095]
e2e: false
paths:
  - ui/src/test/setup.ts
  - ui/vite.config.ts
---

## Goal
UI tests that wait for something to appear use Testing Library's default 1 s limit. Under load (Spotlight
indexing, another gate, the CI runner; load average above 20) a wait can run out just past it: T-082's merge
failed on `App.test.tsx` "opens the library frame on the first profile in developer mode" after 1015 ms, with the
app still showing "Opening the developer screen". Raise the shared limit so a slow machine fails no test, without
slowing a passing run.

## Acceptance
- [ ] `ui/src/test/setup.ts` sets Testing Library's `asyncUtilTimeout` (it covers `findBy*` and `waitFor`) to 5 s,
      with a comment on why. `vi.waitFor` calls are not covered by it; name in the Log any that rely on its 1 s
      default and are at risk, but leave changing them to a later task unless a one-line shared option does it.
- [ ] A run of the whole UI suite with the machine loaded (for example `yes > /dev/null` on every core for the
      duration) passes; paste the loaded run's tail and how the load was made. Stop the load afterwards.
- [ ] `scripts/gate.sh fast` passes.

## Log
- 2026-12-19 `vi.waitFor` keeps Vitest's fixed 1 s default (no shared option in 5.1.2); 79 calls rely on it. Timed
  under load ~36: longest 258 ms (GameLogDetails.test.tsx:193); others at risk wait for the first load after render
  (Download.test.tsx:76 `ready()`, Play.test.tsx:97 `enabledPlay()`, PlayTerms.test.tsx:170, MainAction.test.tsx
  109/230/323), 58 to 137 ms each. Left unchanged.

## Result
Merged 947317b (2026-12-19), full gate PASS. setup.ts sets Testing Library's asyncUtilTimeout to 5 s; vite.config.ts
sets testTimeout 15 s so a 5 s wait that runs out reports what it waited for. The whole suite passed 375/375 with
12 `yes` processes loading every core; it also passed under that load without the change, so the 1015 ms failure
was not reproduced.
