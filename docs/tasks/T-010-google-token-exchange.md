---
id: T-010
title: Exchange a Google sign-in token for a stored account token
milestone: M3a
area: backend
status: in_progress
depends_on: [T-009]
e2e: false
paths:
  - crates/launcher-core/src/http.rs
  - crates/launcher-core/src/google/**
  - crates/launcher-core/src/endpoints.rs
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/tests/google_auth*.rs
  - crates/launcher-core/tests/fixtures/google/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
---

## Goal
`launcher-core` trades the `oauth_token` cookie from Google's sign-in page for a long-lived account token at the
auth endpoint, stores it in the token store (T-009), and fetches short-lived service tokens (`ac2dm`, `androidmarket`)
from it. `bmac google sign-in --oauth-token-stdin` runs the exchange with the token read from stdin.

## Acceptance
- [ ] `cargo test -p launcher-core google::auth` passes against `mockito` with fixture response bodies: success
      (`Token`, `Email`, `Auth`), `Error=BadAuthentication`, `Error=MissingDroidguard`, missing `Token`, HTTP 403
- [ ] A test asserts the request form fields and headers (from ADR-006) and that the fixture token appears in no
      error text, `Debug` output or return value other than the redacting type from T-009
- [ ] The CLI reads the token from stdin only (never argv or env) and prints `signed in as <e-mail>` or the error
      kind; a `bmac` binary test with `BMAC_GOOGLE_BASE_URL` and `BMAC_TOKEN_STORE=memory` covers both
- [ ] Service tokens are kept in memory for the process only, with their expiry; a test shows a cached token is
      reused before expiry and refetched after
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- The sign-in window (T-017). Device check-in (T-012). Password sign-in (upstream's `Email`/`Passwd` path):
  bmac never handles a Google password.

## Context
- From S-6 (ADR-006): extend `crates/launcher-core/src/http.rs` here for every later Google request, not just
  this one: POST bodies (form and gzip), per-request headers and user agent, the body of 4xx answers (auth puts
  `Error=` there; never log it), no redirects (`max_redirects(0)`) and HTTPS only in release builds.
- ADR-002 step 2; `[gpa] lib/playapi/login.cpp:12-59` (form fields, `ACCESS_TOKEN=1`, `add_account=1`,
  `droidguard_results=null`), `:61-109` (response `key=value` lines), `:126-134` (service tokens). Apache-2.0:
  read for behaviour, write fresh Rust (subject to ADR-005).
- `BMAC_GOOGLE_BASE_URL` overrides `https://android.clients.google.com` only when `cfg(debug_assertions)` (T-002 pattern).
- Never log or print the URL with its query, the form body, cookies or any token. Fixture tokens are obvious fakes
  (for example `fake-oauth-token-for-tests`).
- Hard rule 2: agents never type a real token into this command. Only Nasir may, in T-023.

## Log
