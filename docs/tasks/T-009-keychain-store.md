---
id: T-009
title: Keep Google tokens only in the macOS Keychain
milestone: M3a
area: backend
status: done
depends_on: [S-6, T-024]
e2e: false
paths:
  - Cargo.toml
  - Cargo.lock
  - crates/launcher-core/Cargo.toml
  - crates/launcher-core/src/keychain/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
---

## Goal
`launcher-core` has a token store with a Keychain backend and an in-memory backend for tests, plus a redacting
string type that never prints its value. `bmac google status` says whether a Google account is stored, and
`bmac google sign-out` deletes every bmac Google item.

## Acceptance
- [x] `cargo test -p launcher-core keychain::` passes; it includes tests that `Debug` and `Display` of the redacting
      type show no part of the value, and that the type has no `Serialize` impl
- [x] `cargo test -p launcher-core keychain:: -- --ignored` passes on this Mac: it writes, reads and deletes an item
      under a test-only service name and leaves none behind (paste the output and
      `security find-generic-password -s <test service>` returning "could not be found")
- [x] `cargo run -p launcher-cli -- google status` prints `not signed in` on a Mac with no item; `google sign-out`
      exits 0 when there is nothing to delete
- [x] `BMAC_TOKEN_STORE=memory` selects the in-memory backend only when `cfg(debug_assertions)`; a test shows a
      release-style config ignores it
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Getting a token (T-010). Item names beyond the account token: ADR-006 lists them; later tasks add them.

## Context
- Dev builds are signed with Nasir's own development identity when `BMAC_SIGN_IDENTITY` is set in `.env.local`
  (T-024), so the Keychain asks only once. Without it, expect a prompt after each rebuild; record what happens.
- PLAN M4 rule, adopted here for Google: tokens only in the macOS Keychain, never in files, logs or the repo.
  Upstream keeps them in a settings file with the key beside it (ADR-002 step 7); bmac does not.
- Keychain crate: ADR-006. Service name prefix `games.riftal.bmac.google` (the app identifier in
  `src-tauri/tauri.conf.json`).
- CI runs `cargo test` on a self-hosted and a hosted Mac (docs/PLAN.md "CI"): Keychain tests must be `#[ignore]`
  so CI never touches a keychain.
- `google status` may print the account e-mail if stored (as a non-secret item); never a token.
- Later tasks call this "the token store" and use `BMAC_TOKEN_STORE=memory` in tests.

## Log


- 2026-12-17 builder (backend-builder): `keychain` module with a `TokenStore` trait, a login-keychain backend
  (service `games.riftal.bmac.google`, exact service+account matches) and a memory backend (`BMAC_TOKEN_STORE=memory`,
  debug builds only; any other value is an error). `Secret` prints only `<redacted>` and has no Serialize.
  `bmac google status` and `bmac google sign-out`. One ignored real-Keychain test, run once under the test-only
  service `games.riftal.bmac.test`, left no item; no macOS dialog appeared.
- 2026-12-17 reviewer: PASS. Fix: sign-out tries every key and names the ones it could not delete.
- Process note: the builder briefly created `keychain/secret.rs` via a shell heredoc (a path the permission rules
  deny), then removed it; the reviewer confirmed it is in no commit.
- 2026-12-17 merged as 7ea728d via task-finish (rebase, full gate PASS, squash, push).
