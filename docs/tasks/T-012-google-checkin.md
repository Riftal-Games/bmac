---
id: T-012
title: Check the device in with Google
milestone: M3a
area: backend
status: in_progress
depends_on: [T-010, T-011]
e2e: false
paths:
  - crates/launcher-core/src/keychain/**
  - Cargo.toml
  - Cargo.lock
  - crates/launcher-core/Cargo.toml
  - crates/launcher-core/src/http.rs
  - crates/launcher-core/src/google/checkin/**
  - crates/launcher-core/src/google/proto/**
  - crates/launcher-core/src/google/mod.rs
  - crates/launcher-core/tests/google_checkin*.rs
  - crates/launcher-core/tests/fixtures/google/**
  - crates/launcher-cli/src/**
---

## Goal
`launcher-core` runs the Android device check-in for the signed-in account and stores `android_id`,
`security_token` and the consistency token as ADR-006 says. `bmac google setup` runs it and prints
`device checked in` (no ids).

## Acceptance
- [ ] `cargo test -p launcher-core google::checkin` passes against `mockito`: the request body is gzip protobuf with
      the profile fields and account cookies (decoded and asserted in the test); a fixture response is parsed and stored
- [ ] A second check-in sends the stored `android_id` and `security_token` (test)
- [ ] An unparseable body or non-200 status gives an error naming the step, with no ids or tokens in it (test)
- [ ] `bmac google setup` with no stored account prints `not signed in` and exits non-zero (binary test)
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- uploadDeviceConfig and toc (T-013).

## Context
- From T-011: `google::device::checkin_request()` builds the profile part; this task adds `version` [14] = 3,
  `fragment` [20] = 0, `checkin.lastCheckinMsec`, the event, account cookies and the returned ids, and must keep
  `checkin_request_sends_no_device_ids` passing (update its exact field set only for fields this task adds).
- From T-010: the service-token request (R2) needs the account e-mail, but `keychain::Key` holds only
  `AccountToken`. Add the e-mail (and the other ADR-006 values check-in produces) as Keychain keys here; sign-out
  must cover them. `http.rs` sends gzip bodies already compressed, so compress here (flate2 is already in the lock).
- From T-008: `download::Download::http_origins` lists plain-http origins allowed in debug builds only; pass the
  mock server's origin from `Endpoints` when the Google endpoint override is active.
- `[gpa] lib/playapi/checkin.cpp:24-33` (account cookie from the `ac2dm` service token), `:43-165` (request and
  response fields, gzip body, Dalvik user agent). Apache-2.0: read for behaviour, write fresh Rust (subject to ADR-005).
- `[ui] googleplayapi.cpp:42-94` keeps check-in state in a settings group; bmac uses the token store (T-009).
- Never log or print `android_id`, `security_token` or the account cookie.

## Log
