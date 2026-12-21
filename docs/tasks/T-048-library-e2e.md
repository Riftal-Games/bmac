---
id: T-048
title: Drive the profile library end to end against the mock
milestone: M3b
area: infra
status: done
depends_on: [T-043, T-047]
e2e: true
paths:
  - e2e/specs/**
  - e2e/wdio.conf.ts
  - crates/launcher-core/examples/mock_google.rs
---

## Goal
One E2E spec drives the library as a player would: profiles, the account menu and the main action, against the local
mock.

## Acceptance
- [ ] A new `e2e/specs/library.e2e.ts` (runs after google-download, so the newest version is installed) finds the
      "Default" profile selected and `profiles.json` in the data folder; choosing the installed version in the picker
      shows Play, enabled (the stand-in client checks the files).
- [ ] It creates "Survival" and "Second" on the installed version (the sheet says "Create"), renames "Second",
      deletes it after the confirm, and the sidebar follows each step. The spec order in wdio.conf.ts is explicit and
      runs library.e2e.ts last, so its sign-out leaves no other spec signed out.
- [ ] It opens the account menu, signs out through the confirm, then sees "Sign in to play" in the header and "Sign
      in" in the corner.
- [ ] The spec checks that no request went to another host and that the Keychain is unchanged, as google-download
      does; `BMAC_WDIO_PORT=4485 scripts/gate.sh full` passes, and with `BMAC_SCREENSHOTS=1` the screenshots for
      Nasir's review are saved under e2e/screenshots (not committed).

## Out of scope
- The download progress card in E2E: the mock's files finish too fast to see it; unit tests cover it (T-042).
- A profile on a version that is not installed, and a greyed Play: bmac lists only versions with a launch recipe
  (1.26.71.1 alone), and the stand-in client makes the installed one playable. Unit tests cover both (T-044, T-040).

## Context
- wdio starts the app once for the whole run (tauri-service's embedded provider) and gives each spec file its own
  WebDriver session, against one data folder and one mock (e2e/wdio.conf.ts). In-memory state carries over between
  spec files: the sign-in, the selected profile and the last game's notice.
- Menus and Select open on pointerdown in Radix; use the keyboard in the spec where a click does not open them.

## Log
- 2026-12-21 Builder stopped before building: the "older" version and the greyed Play can't happen in E2E (only
  1.26.71.1 has a recipe, so the picker offers nothing else; wdio's stand-in client makes Play enabled; both predate
  T-068). Main session rewrote Acceptance 1 and 2 to match and moved both cases to Out of scope.
- 2026-12-21 Builder: e2e/specs/library.e2e.ts (15 steps: Default and profiles.json, Play enabled, Delete off for the
  only profile, create Survival and Second, rename, delete after the confirm, sign out through the confirm, host and
  Keychain checks); wdio.conf.ts lists the specs in order with library last and throws if the folder and the list
  disagree. No UI or mock changes.
- 2026-12-21 Review PASS. The crash line still on Default comes from play.e2e.ts in the same app process (the notice
  is React state, cleared by the next Play or Stop): intended. Nits taken in 2fa2058 (wdio comment, recursive guard,
  explicit timeouts, a helper renamed to fillNewProfile). Context corrected on main in 7a46562.
- 2026-12-21 Merged as 9052a06 (full gate PASS: 4 spec files, 2 + 19 + 8 + 15 passing).
