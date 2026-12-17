---
id: T-017
title: Sign in to Google in a bmac window
milestone: M3a
area: backend
status: done
depends_on: [S-7, T-010]
e2e: false
paths:
  - src-tauri/src/**
  - src-tauri/Cargo.toml
  - Cargo.lock
  - crates/launcher-core/src/google/signin/**
  - crates/launcher-core/src/google/mod.rs
  - crates/launcher-core/src/endpoints.rs
---

## Goal
An async Tauri command `google_sign_in` opens a separate window on Google's embedded Android sign-in page, waits
for the `oauth_token` cookie as ADR-007 describes, closes the window, and hands the token to the T-010 exchange.
`google_status` and `google_sign_out` wrap the T-009 commands. The UI only ever receives
`{ state, email? }` or an error kind.

## Acceptance
- [x] `cargo test -p launcher-core google::signin` passes: the cookie-picking function finds `oauth_token` (and
      `user_id` if ADR-007 needs it) for the sign-in host only, ignores other hosts, and returns the redacting type
- [x] `cargo test -p bmac-app` passes, including tests that the command's result type serialises with no token field
      and that cancel (window closed) and timeout map to `cancelled` and `timed_out`
- [x] `grep -rn google-sign-in src-tauri/capabilities src-tauri/capabilities-e2e` prints nothing: the sign-in window
      has no IPC access
- [x] The sign-in window uses a non-persistent data store (`incognito(true)`); no cookie outlives the window (code
      cited in the report)
- [x] `scripts/gate.sh fast` passes

## Out of scope
- UI (T-019). Real sign-in: only Nasir signs in, in T-023. A fake sign-in page for automated runs is T-022.

## Context
- From T-010/T-012: hand the token to `google::sign_in` (it wraps `auth::sign_in`, stores the e-mail and clears the
  previous check-in), wrapping it in `Secret` at once. Tests needing a plain-http mock are `#[cfg(debug_assertions)]`;
  `BMAC_GOOGLE_SIGNIN_URL` follows the endpoints.rs debug-only pattern with a release test (the full gate runs
  release tests and fails if src-tauri gains `cfg(not(debug_assertions))` code). Before reporting also run release
  clippy and release tests.
- ADR-007 (S-7): APIs, completion detection, `window.mm` stub, user agent, threading rule for `cookies()`.
- From S-7 (measured): use `cookies()`, never `cookies_for_url()`. `cookies_for_url` panics in the calling thread
  once the window is closed (tauri-runtime-wry 2.12.5 lib.rs:1694, RecvError) and matches the domain exactly, so it
  misses `.google.com` cookies. Do the domain match in a launcher-core function with tests (other host, parent
  domain, no cookie, IP host). Window: label `google-sign-in`, incognito, devtools off, `on_new_window` refuses
  popups, `on_navigation` https only (plus the debug override), default user agent, log nothing.
- Nasir (2026-12-17): the sign-in window times out after 10 minutes without the cookie and says so; closing it
  cancels. If Google blocks the window, do not change the user agent: stop and report (decided at T-023).
- Sign-in URL: `[sign] src/googleloginwindow.cpp:24`. `BMAC_GOOGLE_SIGNIN_URL` overrides it only when
  `cfg(debug_assertions)` (T-022 points it at a local fake page on `localhost`). Match cookies by the sign-in URL's
  host string (see the S-7 note above).
- Never log the page URL, cookies, or the token; no `println!`/`eprintln!` in the sign-in path.
- Hard rule 2: the user types their own credentials into Google's page; bmac reads no form field and injects no
  script that does.
- Logic (cookie choice, timeout policy) lives in `launcher-core`; `src-tauri` only creates the window and calls it.

## Log


- 2026-12-17 builder (backend-builder): `google::signin` (dot-boundary cookie match on the sign-in host, navigation
  policy, 10-minute timeout, `AccountState {state, email?}`, `ErrorKind`); `SignInPage` with the debug-only
  `BMAC_GOOGLE_SIGNIN_URL`; src-tauri `google_sign_in` (incognito, devtools off, popups denied, https-only
  navigation, `cookies()` polled from spawn_blocking, cancel on Destroyed), `google_status`, `google_sign_out`.
- 2026-12-17 reviewer: PASS; the page cannot reach app IPC, no cookie-match bypass, no leak. Fixes: an override on
  the app's dev origin is refused (it would be a local origin with IPC); an injectable clock so a regression fails at
  once; a release test through `from_env`.
- Size: about 1,050 lines (about half tests) against the 400-line rule. Accepted.
- 2026-12-17 merged as ce8b80c via task-finish (rebase, full gate with E2E PASS, squash, push).
- Open for T-023: whether Google accepts this window and whether the navigation filter blocks part of its flow.
