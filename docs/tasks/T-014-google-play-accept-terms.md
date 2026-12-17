---
id: T-014
title: Accept Google Play terms only after an explicit user step
milestone: M3a
area: backend
status: todo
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
- [ ] `TermsConsent` has no `Default`, no public fields and one constructor documented as "call only from a
      user's explicit action"; a test shows `accept_terms` sends `tost=<stored token>` and `toscme=false`
- [ ] `bmac google terms` (no flag) prints the terms text and `Run "bmac google terms --accept" to accept`, and
      sends nothing to `acceptTos` (binary test against `mockito`, asserting zero hits)
- [ ] `bmac google terms --accept` when Google asks for no terms prints `nothing to accept` and sends nothing (test)
- [ ] Any later Play call made while terms are required fails with `TermsNotAccepted`, not a silent accept (test)
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- The UI consent screen (T-020). Opting in to marketing e-mails: bmac never does.

## Context
- FLAG: this replaces upstream's silent `accept_tos` (ADR-002 step 3). Nasir asked for an explicit step: the user
  must see that Google asks for terms acceptance and click (or pass `--accept`) themselves. Never call `acceptTos`
  from setup, download or retry code paths.
- `[gpa] lib/playapi/api.cpp:164-169` (`acceptTos` form: `toscme`, `tost`); `src/common.cpp:249-271` (the
  prompting CLI). Apache-2.0: read for behaviour, write fresh Rust (subject to ADR-005).

## Log
