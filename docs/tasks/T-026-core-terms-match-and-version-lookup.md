---
id: T-026
title: Move the shown-terms check and the version lookup into launcher-core
milestone: M3a
area: backend
status: done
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
- [x] `play::accept_shown_terms(store, shown, consent)` (name as fits) returns accepted, nothing to accept, or
      terms changed; with changed terms it sends nothing (tests against `mockito`, zero `acceptTos` hits)
- [x] `bmac google terms --accept` uses it with the text it just printed; `google_accept_terms` uses it with `shown`
- [x] One `versiondb` function maps a name to its code; the CLI (`versions check`, `versions download`) and
      `versions_download` call it; an unknown name is refused (tests)
- [x] `TermsConsent::from_user_action` is still called only by the CLI's `--accept` branch and
      `google_accept_terms` (source-scan test in src-tauri still passes)
- [x] `scripts/gate.sh fast`, release clippy and release tests pass

## Out of scope
- Any change to the IPC contract or the UI.

## Context
- From T-018's review: the comparison sits in src-tauri/src/google.rs:253-279 and the lookup is duplicated in
  src-tauri/src/download.rs:215-219 and crates/launcher-cli/src/main.rs:296-307.
- Consent (ADR-002, Nasir's decision): terms are accepted only by the user's explicit action; never widen who can
  build a `TermsConsent`.

## Log
- 2026-12-17 backend-builder: `play::accept_shown_terms(http, google, store, shown, consent)` (consent closure runs
  only after Google's raw terms equal `shown`; `accept_terms`, `terms` and `Terms` are now crate-only) and
  `versiondb::code_of`; the CLI (`google terms --accept`, `versions check`, `versions download`) and src-tauri call
  them. The CLI now reads the terms twice (print, then re-read and compare), as the app does.
- 2026-12-17 reviewer: PASS; every mutation caught. Fixes: crate-only `terms`, the source scan checks
  `accept_shown_terms` and `TermsConsent` stay in google.rs.
- 2026-12-17 merged as fd157a2 via task-finish (rebase, full gate with E2E PASS, squash, push).
