---
id: T-022
title: Test sign-in, terms and download end to end against a local mock Google
milestone: M3a
area: infra
status: done
depends_on: [T-021]
e2e: true
paths:
  - e2e/**
  - crates/launcher-core/examples/**
  - crates/launcher-core/Cargo.toml
  - Cargo.lock
---

## Goal
An E2E spec drives the real app through sign-in, terms and a download, with every network call answered by a local
mock server that bmac's debug endpoint overrides point at. No request leaves the machine.

## Acceptance
- [x] `pnpm -C e2e test` passes, including `e2e/specs/google-download.e2e.ts`: sign in (fake page sets a fake
      `oauth_token`), the terms screen appears, Accept, Download the newest listed version, the finished path is shown
- [x] The spec asserts the mock's `acceptTos` hit count is 0 before the Accept click and 1 after
- [x] The run uses `BMAC_TOKEN_STORE=memory` and a temp `BMAC_DATA_DIR`; afterwards the temp dir holds the expected
      version folder and the login Keychain has no new bmac item
- [x] The mock server logs every request path; the spec fails if any request targets a host other than the mock
- [x] `scripts/gate.sh full` passes (paste the last 20 lines, including the new spec)

## Out of scope
- A real Google account or any Google host. Screenshots of Google's real page.

## Context
- Main session, 2026-12-17: e2e/wdio.conf.ts already passes `env: { BMAC_TOKEN_STORE: "memory" }` to the app
  (T-019; @wdio/tauri-service 1.5.1 merges `options.env` after `process.env`, verified in its source), so the
  environment does reach the app. Add the mock's variables there the same way; a temp `BMAC_DATA_DIR` per run.
- UI as merged (T-019/T-020/T-021): read ui/src/google/ and ui/src/versions/ for the exact button names and texts.
  The terms dialog opens on the terms text; Accept is a button named "Accept". Download buttons are named
  "Download <name>". The developer screens are on in debug builds (`__BMAC_DEV__`).
- Also check in the real window that "Copy path" works (WKWebView `navigator.clipboard`); if it fails, record it
  and say so, don't fix UI here (ui/ is outside this task's paths).
- Keychain check: `security find-generic-password -s games.riftal.bmac.google` with no `-w` before and after, and
  compare exit codes only; never print or read a secret.
- From T-005's review: debug E2E builds turn developer mode on, so every E2E run currently fetches the real
  version list. Point the version endpoints at the local mock for all E2E runs (BMAC_VERSIONDB_URL works in debug builds).
- Mock server: a `launcher-core` example (feature `fixtures`) that serves the versiondb list, a fake sign-in page,
  auth, checkin, `toc` (terms required), `acceptTos`, `delivery`, and synthetic APKs from `apk::fixture` (T-006).
  It encodes responses with the same protobuf types the client uses, prints its base URL, and the wdio config
  starts it and sets `BMAC_VERSIONDB_URL`, `BMAC_GOOGLE_BASE_URL`, `BMAC_GOOGLE_SIGNIN_URL` for the app.
  Check that `@wdio/tauri-service` 1.5.1 passes the environment through to the app; if not, say so and stop.
- From S-7: never serve the fake sign-in page on port 1420 (`devUrl`); a page on that origin counts as local and can
  call bmac's commands.
- Serve the fake sign-in page on `localhost`, not `127.0.0.1`: wry's `cookies_for_url` compares
  `cookie.domain()` with `url.domain()`, and `Url::domain()` is `None` for an IP address
  (`wry-0.57.4/src/wkwebview/mod.rs:1278-1299`).
- The fake page sets the cookie and then ends the flow the way ADR-007 says the real page does (for example the
  `#close` fragment), with no user input.
- ADR-004: WebdriverIO setup, ports, `e2e` feature, debug build (so the `cfg(debug_assertions)` overrides apply).

## Log
- 2026-12-18 backend-builder: `examples/mock_google.rs` (fixtures feature; 127.0.0.1 on a free port, never 1420;
  versiondb, fake sign-in page on `localhost` ending with `#close`, auth, checkin, userSettings, toc, counted
  acceptTos, delivery, synthetic APKs; exits when stdin closes) and `e2e/specs/google-download.e2e.ts`. The app also
  gets `ALL_PROXY` pointing at the mock (`NO_PROXY=localhost`), so any request for another host from the Rust side is
  refused and recorded; WKWebView ignores proxies, so the main window's resources are checked separately.
- 2026-12-18 reviewer: PASS; the proxy trap proven with a `.invalid` host (CLI and app), an auto-accept mutation fails
  the spec. Fixes: the Keychain check compares the item's `mdat` attribute (no `-w`, no `-g`, never printed) and fails
  loudly if the item exists but the date can't be read; no flake on a fast sign-in window; mock errors logged; temp
  folder guard; 10 s mock start timeout.
- Copy path checked once in the real window (`BMAC_CHECK_CLIPBOARD=1`): "Path copied." and `pbpaste` returned the
  version folder. That run replaced the system clipboard once; the check is off by default.
- Open: the `mdat` parsing fixture is from memory; the first E2E run after T-023 (item exists) settles it.
- E2E proven by the spec itself (builder, reviewer and task-finish runs); no separate e2e-tester pass.
- Size: about 700 lines against the 400-line rule.
- 2026-12-18 merged as 2c374bf via task-finish (rebase, full gate with E2E PASS: 7 passing, 1 skipped, squash, push).
