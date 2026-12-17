---
id: T-014
title: Accept Google Play terms only after an explicit user step
milestone: M3a
area: backend
status: done
depends_on: [T-013]
e2e: false
paths:
  - crates/launcher-core/src/http.rs
  - crates/launcher-core/src/google/play/**
  - crates/launcher-core/src/google/mod.rs
  - crates/launcher-core/tests/google_play*.rs
  - crates/launcher-core/tests/fixtures/google/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
---

## Goal
`launcher-core` calls `acceptTos` only with a `TermsConsent` value that callers can create solely from a user
action, and always with marketing e-mails off. `bmac google terms` prints the terms Google sent;
`bmac google terms --accept` accepts them.

## Acceptance
- [x] `TermsConsent` has no `Default`, no public fields and one constructor documented as "call only from a
      user's explicit action"; a test shows `accept_terms` sends `tost=<stored token>` and `toscme=false`
- [x] `bmac google terms` (no flag) prints the terms text and `Run "bmac google terms --accept" to accept`, and
      sends nothing to `acceptTos` (binary test against `mockito`, asserting zero hits)
- [x] `bmac google terms --accept` when Google asks for no terms prints `nothing to accept` and sends nothing (test)
- [x] Any later Play call made while terms are required fails with `TermsNotAccepted`, not a silent accept (test)
- [x] `scripts/gate.sh fast` passes

## Out of scope
- The UI consent screen (T-020). Opting in to marketing e-mails: bmac never does.

## Context
- From T-013: `tosToken` is never stored. `bmac google terms --accept` runs `google::play::setup` (or a toc) in the
  same process, shows the terms, and sends that fresh token; "stored token" in the acceptance means the token from
  the toc just read, held in memory. Tests needing the plain-http mock are `#[cfg(debug_assertions)]`; before
  reporting also run `cargo clippy --release --workspace --exclude bmac-app --all-targets -- -D warnings`.
- Review follow-ups from T-013 (in this task's paths): a GET over its size limit gives `TooLarge` (test); a test for
  the request timeout if quick; `hidden()` also drops U+00AD, U+034F, U+180E, U+3164, U+206A-206F, U+FFF9-FFFB,
  U+FE00-FE0F, U+E0100-E01EF; printed terms turn U+0085, U+2028, U+2029 into a line break.
- FLAG: this replaces upstream's silent `accept_tos` (ADR-002 step 3). Nasir asked for an explicit step: the user
  must see that Google asks for terms acceptance and click (or pass `--accept`) themselves. Never call `acceptTos`
  from setup, download or retry code paths.
- `[gpa] lib/playapi/api.cpp:164-169` (`acceptTos` form: `toscme`, `tost`); `src/common.cpp:249-271` (the
  prompting CLI). Apache-2.0: read for behaviour, write fresh Rust (subject to ADR-005).

## Log


- 2026-12-17 builder (backend-builder): `TermsConsent` (private field, no derives, one constructor
  `from_user_action()`); `accept_terms` takes it by value, sends `toscme=false` and the fresh tosToken once (no 401
  retry), requires `acceptTosResponse` [22]. `bmac google terms [--accept]` prints the cleaned terms before sending.
  `play::ready()` fails with `TermsNotAccepted` while terms are required (first caller: T-015). T-013 follow-ups
  done (GET size-limit and timeout tests, more invisible characters, line separators).
- Main-session decision: the debug-only `BMAC_TOKEN_STORE_SEED` (a file of fake key=value lines for the memory store)
  is accepted for CLI binary tests; release builds cannot reach it.
- 2026-12-17 reviewer: PASS; no way found to accept without the explicit action. Fixes: the timeout test now proves
  the request timeout; accept errors have their own wording.
- 2026-12-17 merged as c17f792 via task-finish (rebase, full gate PASS, squash, push).
