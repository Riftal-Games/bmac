---
id: T-026
title: Move the shown-terms check and the version lookup into launcher-core
milestone: M3a
area: backend
status: in_progress
depends_on: [T-018]
e2e: false
paths:
  - crates/launcher-core/src/google/play/**
  - crates/launcher-core/src/versiondb/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
  - src-tauri/src/**
---

## Goal
The rule "accept the Google Play terms only if they equal the text the user was shown" and the lookup from a
version name to its version code live in launcher-core, so the `bmac` CLI and the app share them. src-tauri and the
CLI become thin callers.

## Acceptance
- [ ] `play::accept_shown_terms(store, shown, consent)` (name as fits) returns accepted, nothing to accept, or
      terms changed; with changed terms it sends nothing (tests against `mockito`, zero `acceptTos` hits)
- [ ] `bmac google terms --accept` uses it with the text it just printed; `google_accept_terms` uses it with `shown`
- [ ] One `versiondb` function maps a name to its code; the CLI (`versions check`, `versions download`) and
      `versions_download` call it; an unknown name is refused (tests)
- [ ] `TermsConsent::from_user_action` is still called only by the CLI's `--accept` branch and
      `google_accept_terms` (source-scan test in src-tauri still passes)
- [ ] `scripts/gate.sh fast`, release clippy and release tests pass

## Out of scope
- Any change to the IPC contract or the UI.

## Context
- From T-018's review: the comparison sits in src-tauri/src/google.rs:253-279 and the lookup is duplicated in
  src-tauri/src/download.rs:215-219 and crates/launcher-cli/src/main.rs:296-307.
- Consent (ADR-002, Nasir's decision): terms are accepted only by the user's explicit action; never widen who can
  build a `TermsConsent`.

## Log
