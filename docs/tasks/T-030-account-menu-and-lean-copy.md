---
id: T-030
title: Move the Google account into a corner avatar menu and cut screen text to what the user acts on
milestone: M3a
area: ui
status: done
depends_on: [T-029]
e2e: false
paths:
  - ui/src/**
  - e2e/specs/google-download.e2e.ts
---

## Goal
The Google account lives where apps usually put it: an avatar in the top corner of the window. Every screen says only
what the user needs to act on. Nasir's feedback at T-023 (2026-12-18): the account card "doesn't make sense to show
here", and the reassurance text ("bmac does not read your password", "never signs you up for marketing e-mails",
"Downloads are available for this account") is unneeded and reads as defensive.

## Acceptance
- [ ] Signed in: a round avatar (the account's initial) in the window's top-right corner. Click or Enter opens a menu
      (Radix DropdownMenu) with the e-mail and "Sign out"; sign-out asks to confirm in one short dialog. Signed out:
      the same spot shows a "Sign in" button that starts the Google sign-in. While waiting for Google, the spot shows
      a small spinner with an accessible name; cancel or time-out returns it to "Sign in" with one short error line
      where needed.
- [ ] The account card is gone from the Get the game screen.
- [ ] Terms: no status row while terms are accepted or not required. When Google asks, the terms dialog opens by
      itself; after Not now, the download area says one line ("Accept Google Play's terms to download") with a
      "Review terms" button. The dialog keeps Google's text, Not now and Accept, and drops the marketing line.
- [ ] Copy pass over ui/src: remove reassurance and explanation text the user doesn't act on (the sign-in notice
      points, "bmac does not read your password", the marketing line, "Downloads are available…", "Google Play is
      ready", and similar). Keep: errors with what to do, the reason a Download button is off, terms text, and
      accessible names. List every string removed or shortened in the Log.
- [ ] Consent rules from T-020 unchanged: only the Accept click calls `google_accept_terms`, with the raw content.
      Existing consent tests keep passing; update texts in tests, not the rules.
- [ ] The E2E spec follows the new UI (avatar, menu); it still checks acceptTos 0 before Accept and 1 after.
- [ ] Accessibility: the menu is keyboard-operable, focus returns to the avatar on close, one live region.
- [ ] `scripts/gate.sh fast` passes; E2E runs at merge.

## Context
- Screens from T-019 (account), T-020 (terms), T-021/T-029 (download). Keep the single live-region pattern.
- Copy rule for all later UI tasks: say what the user needs to act on, nothing more. No reassurance or
  "bmac never…" statements; ADRs and docs carry the reasoning.

## Log
- 2026-12-18 main session: opened at Nasir's request during T-023.
- 2026-12-18 main session: on hold. Nasir asked for a whole-UI redesign (concepts to choose from); this task is rewritten from the chosen concept.
- 2026-12-18 main session: closed without building; replaced by the concept A tasks (ADR-008).
