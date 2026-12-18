---
id: T-034
title: Move the Google account into an avatar menu in the sidebar's corner
milestone: M3b
area: ui
status: done
depends_on: [T-032]
e2e: true
paths:
  - ui/src/versions/Download.test.tsx
  - ui/src/versions/downloadText.ts
  - ui/src/test/setup.ts
  - ui/src/google/**
  - ui/src/library/**
  - ui/src/versions/GetTheGame.tsx
  - ui/src/versions/GetTheGame.test.tsx
  - ui/src/App.test.tsx
  - e2e/specs/google-download.e2e.ts
---

## Goal
The Google account lives in the sidebar's bottom corner as an avatar menu (e-mail, Sign out), never as a card.

## Acceptance
- [x] Signed in: a button named "Account" (the e-mail's initial in a round avatar, the e-mail truncated) opens a Radix
      DropdownMenu with the e-mail and "Sign out". Sign out asks once in an AlertDialog ("Sign out of Google?",
      Cancel and Sign out, no other text). The menu opens with Enter, Space or ArrowDown and closes with Escape;
      focus returns to the avatar, or to "Sign in" after a sign-out. Tests.
- [x] Signed out: the corner shows "Sign in"; while Google's window is open it shows a spinner named "Signing in";
      a cancelled sign-in shows nothing extra; other failures show one short line with what to do; a failed account
      check shows "Couldn't check the account" with Retry. Tests per state.
- [x] The account card is gone (GoogleAccount.tsx, the "Before you sign in" notice, the badges, the PlayStatus rows).
      The frame owns `useGoogleAccount` and `useGoogleTerms` and mounts PlayTermsDialog, which still opens by itself
      when Google asks. After Not now, Get the game's reason line reads "Accept Google Play's terms to download" with
      a "Review terms" button that reopens it. T-020's consent tests pass unchanged in substance: only the Accept
      click calls `google_accept_terms`, with the raw content.
- [x] The E2E spec follows: it signs in through "Sign in", finds the e-mail in the open account menu, checks
      `accept_tos` 0 before Accept and 1 after, and waits for the Download button to enable instead of the removed
      "terms accepted" row. `BMAC_WDIO_PORT=4465 scripts/gate.sh full` passes.
- [x] `scripts/gate.sh fast` passes; the account state is announced through one `role="status"` region.

## Out of scope
- "Sign in to play" in the profile header (T-040). Rewording download failures (T-047).

## Context
- Replaces T-030 (closed; its acceptance is the input here). Mockups: A2-Download.html shows the open menu,
  A5-SignedOut.html the signed-out corner. There is no display name, only the e-mail.
- `useGoogleAccount` and `useGoogleTerms` do not change; they move up so the corner, the terms dialog and GetTheGame
  share one instance each. GetTheGame's block reasons that name "the Google account card" must name the account menu.
- Radix DropdownMenu opens on pointerdown. If a WebDriver click does not open it, the spec focuses the trigger and
  presses Enter, which the menu must support anyway.
- About 350 added lines; deleting GoogleAccount.tsx and its tests comes on top.
- Runs in parallel with T-033, T-035, T-036 and T-037 (no shared paths).

## Log
- 2026-12-18 ui-builder stopped: Download.test.tsx renders GetTheGame without the new props and checks the old texts. Main session added it, downloadText.ts (only to drop the two mentions of "the Google account card") and test/setup.ts (a ResizeObserver stand-in for Radix under jsdom) to paths.
- 2026-12-18 ui-builder: AccountCorner (Sign in / Signing in / avatar with Radix menu: e-mail, Sign out with one
  confirm), card and status rows deleted, the frame owns useGoogleAccount/useGoogleTerms and the terms dialog;
  Get the game takes them as props with "Accept Google Play's terms to download" + Review terms. Motion's tap
  animation opened and closed the menu on Enter; the trigger is a plain button with a CSS press. The hostile-terms
  test now allows aria-hidden SVG outside the dialog (sidebar icons), none in it.
- 2026-12-18 reviewer: PASS. Fix round: focus after Retry and after Not now over Settings goes to a visible
  control; the chevron no longer turns.
- 2026-12-18 merged as 1658f99 via task-finish (full gate with E2E PASS).
