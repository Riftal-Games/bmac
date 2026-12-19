---
id: T-096
title: Give the UI tests' waits room on a loaded machine
milestone: M1
area: ui
status: in_progress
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
