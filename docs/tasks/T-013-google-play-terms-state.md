---
id: T-013
title: Read whether Google Play asks for terms acceptance
milestone: M3a
area: backend
status: done
depends_on: [T-012]
e2e: false
paths:
  - crates/launcher-core/src/google/checkin/mod.rs
  - crates/launcher-core/src/google/checkin/tests.rs
  - crates/launcher-core/src/keychain/mod.rs
  - crates/launcher-core/src/keychain/tests.rs
  - crates/launcher-cli/tests/google.rs
  - crates/launcher-core/src/http.rs
  - crates/launcher-core/src/google/play/**
  - crates/launcher-core/src/google/proto/**
  - crates/launcher-core/src/google/mod.rs
  - crates/launcher-core/tests/google_play*.rs
  - crates/launcher-core/tests/fixtures/google/**
  - crates/launcher-cli/src/**
---

## Goal
After check-in, `bmac google setup` finishes Play's device setup (`toc`, and `uploadDeviceConfig` when the `toc`
answer asks for it) and reports the terms state: `terms: accepted or not required`, or `terms: Google asks you to
accept the Google Play terms` followed by the text Google sent. Nothing is accepted here.

## Acceptance
- [x] `cargo test -p launcher-core google::play` passes against `mockito`: `toc` with `requiresUploadDeviceConfig`
      triggers one `uploadDeviceConfig` and a second `toc`; `device_config_token` and `toc_cookie` are stored as
      ADR-006 says
- [x] A `toc` fixture with `tosToken` and `tosContent` gives `TermsState::Required { content, marketing_checkbox_text }`;
      one without gives `TermsState::NotRequired` (tests). The token is kept for T-014, never printed
- [x] A test asserts that no request in this task's flow hits `acceptTos`
- [x] Every Play request carries the headers ADR-006 lists (auth, `X-DFE-Device-Id`, user agent), asserted in a test
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Accepting the terms (T-014). The `details` call for the newest version.

## Context
- Main session, 2026-12-17: `device_config_token` and `toc_cookie` are Keychain keys in `Key::ALL` and `Key::CHECKIN`,
  so sign-out and a sign-in as another account both remove them (ADR-006: tied to the account and its check-in).
- From T-012: after `bmac google setup` the store holds the e-mail, account token, android id and security token;
  `google::auth` gives service tokens (memory cache). Tests needing the plain-http mock must be `#[cfg(debug_assertions)]`
  (the full gate runs release tests). Device ids: send only what Google returned (ADR-006 decision 7).
- FLAG: upstream's Qt UI accepts the Play terms silently (ADR-002 step 3, `[ui] googleplayapi.cpp:106-167`). bmac
  must not. This task only reads and surfaces the state; acceptance needs an explicit user step (T-014, T-020).
- `[gpa] src/common.cpp:235-271` (Google-Play-API's own CLI) is the model: show `tosContent`, ask, and only then
  call `acceptTos`. `[gpa] proto/play_toc.proto:35-57`; `lib/playapi/api.cpp:135-162` (`toc`, `uploadDeviceConfig`,
  headers). Apache-2.0: read for behaviour, write fresh Rust (subject to ADR-005).
- `tosContent` may contain HTML: return it as received; the UI decides how to render it safely (T-020).

## Log


- 2026-12-17 builder (backend-builder): `google::play::setup` sends userSettings and toc, and uploadDeviceConfig plus a
  second toc only when Google asks; stores `device_config_token` and `toc_cookie` (Keychain, in `Key::ALL` and
  `Key::CHECKIN`); keeps `tosToken` in memory only; one token refresh on 401. `Http::get`. Never sends acceptTos.
  Paths widened by the main session (in three steps) to keychain/mod.rs, keychain/tests.rs, checkin/mod.rs,
  checkin/tests.rs and crates/launcher-cli/tests/google.rs; the builder stopped and asked each time.
- 2026-12-17 reviewer: FAIL (round 1): Google's terms text was printed raw (flagged also by an automated security
  check). Fixed: Display strips control, bidi and invisible characters; the raw text stays for the UI. Also: a
  fresh check-in drops the old Play tokens; the 401 test proves a refresh. Re-review PASS, 31 of 33 mutations caught.
- The first task-finish failed at the full gate's release clippy (unused test helpers in release); fixed, nothing
  merged in between. Builders now run release clippy before reporting.
- Size: about 1,100 lines (half tests) against the 400-line rule. Accepted.
- 2026-12-17 merged as 11a299f via task-finish (rebase, full gate PASS, squash, push).
