---
id: T-019
title: Show the Google account state with sign-in and sign-out
milestone: M3a
area: ui
status: in_progress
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
- [ ] `pnpm -C ui test --run` passes, with tests (mocked IPC) for signed out, signing in (window open), signed in as
      an e-mail, cancelled, timed out, Google refused, and sign-out with confirmation
- [ ] Before the first sign-in the screen says, in plain words, that sign-in happens on Google's own page, that bmac
      never sees the password, that bmac is not certified by Google and presents itself to Google Play as an Android
      device, and that the account token is kept in the macOS Keychain (test checks the text is present)
- [ ] Only `ui/src/ipc/` imports `@tauri-apps/api`; `pnpm -C ui lint` passes
- [ ] No component renders or stores a token: the IPC types have no token field (`pnpm -C ui typecheck`)
- [ ] `scripts/gate.sh fast` passes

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
