---
id: T-019
title: Show the Google account state with sign-in and sign-out
milestone: M3a
area: ui
status: done
depends_on: [T-017]
e2e: false
paths:
  - ui/src/**
  - e2e/wdio.conf.ts
  - ui/eslint.config.js
---

## Goal
The "Get the game" screen shows whether a Google account is signed in, a "Sign in with Google" button that calls
`google_sign_in` through `ui/src/ipc/google.ts`, and a sign-out action with confirmation.

## Acceptance
- [x] `pnpm -C ui test --run` passes, with tests (mocked IPC) for signed out, signing in (window open), signed in as
      an e-mail, cancelled, timed out, Google refused, and sign-out with confirmation
- [x] Before the first sign-in the screen says, in plain words, that sign-in happens on Google's own page, that bmac
      never sees the password, that bmac is not certified by Google and presents itself to Google Play as an Android
      device, and that the account token is kept in the macOS Keychain (test checks the text is present)
- [x] Only `ui/src/ipc/` imports `@tauri-apps/api`; `pnpm -C ui lint` passes
- [x] No component renders or stores a token: the IPC types have no token field (`pnpm -C ui typecheck`)
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Terms screen (T-020), download (T-021).

## Context
- From T-017 (merged): error kinds are exactly `cancelled`, `timed_out`, `refused`, `network`, `store`, `window`;
  a second sign-in while the window is open fails with `window`. Check the Rust types in src-tauri/src/google.rs and
  crates/launcher-core/src/google/signin for the exact JSON. Lazy-load the dev screens and respect reduced motion
  (T-021 note).
- Command contract from T-017: `google_sign_in() -> { state: "signed_in", email } | error kind`,
  `google_status() -> { state, email? }`, `google_sign_out()`.
- The account-risk wording reflects ADR-002 option C and question 1. Upstream shows a similar notice
  (`[sign] src/googleloginwindow.cpp:283`).
- Hard rule 2: no credential field in bmac's own UI.

## Log


- 2026-12-17 ui-builder: `ui/src/ipc/google.ts` (typed wrappers, no token field, unknown errors become `unknown`),
  `useGoogleAccount`, `GoogleAccount` card (notice before the first sign-in, waiting, signed in, errors, sign-out
  with a confirmation dialog), lazy-loaded "Get the game" screen in dev mode only.
- 2026-12-17 reviewer: PASS. Required fix: the E2E app (a debug build in dev mode) read the real Keychain through
  `google_status`; e2e/wdio.conf.ts now starts it with `BMAC_TOKEN_STORE=memory` (verified in the
  @wdio/tauri-service 1.5.1 source: merged after process.env). Paths widened by the main session to
  e2e/wdio.conf.ts and ui/eslint.config.js; ESLint now blocks every `@tauri-apps/*` import outside ui/src/ipc.
  Also: one live status region, focus after a failed sign-out, dialog keyboard test, "bmac does not read your
  password". Re-review PASS.
- Note: one E2E run during the build (before the fix) read the real Keychain for bmac's service; it only read.
- Size: about 830 lines against the 400-line rule. Accepted.
- 2026-12-17 merged as 9551ed9 via task-finish (rebase, full gate with E2E PASS, squash, push).
