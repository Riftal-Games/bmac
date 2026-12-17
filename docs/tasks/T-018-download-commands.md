---
id: T-018
title: Drive the Google Play download from Tauri commands
milestone: M3a
area: backend
status: in_progress
depends_on: [T-016]
e2e: false
paths:
  - src-tauri/build.rs
  - src-tauri/capabilities/**
  - src-tauri/capabilities-e2e/**
  - src-tauri/permissions/**
  - src-tauri/src/**
  - src-tauri/Cargo.toml
  - Cargo.lock
---

## Goal
The UI can run the whole download through async Tauri commands: `google_setup` (returns the terms state),
`google_accept_terms`, `versions_download(name, on_event: Channel)` and `versions_download_cancel(name)`.
Each is a thin wrapper over `launcher-core`.

## Acceptance
- [ ] `cargo test -p bmac-app` passes, with serialisation tests for `TermsState` (`not_required` |
      `required { content, marketing_checkbox_text }`) and every download event
      (`started`, `progress { file, done, total }`, `extracting`, `finished { path }`, `failed { kind }`, `cancelled`)
- [ ] No command or event carries a URL, cookie or token (test on the serialised forms)
- [ ] `google_accept_terms` is the only place that builds a `TermsConsent`, with a comment that only the terms
      screen's Accept button may call it; `google_setup` and `versions_download` never accept terms
- [ ] Progress events are throttled (at most about 10 per second per file)
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- UI (T-020, T-021). Download queues or several downloads at once: one at a time, a second call returns `busy`.

## Context
- Main session, 2026-12-17 (after an automated security check of T-017): defence in depth for IPC. Declare every app
  command in an app manifest (`tauri_build::Attributes::new().app_manifest(AppManifest::new().commands(&[...]))` in
  build.rs) and grant them only in the `main` capability (and the E2E one for `main`); every command also refuses a
  caller window whose label is not `main`. Tests: the sign-in window label is refused. Navigation in the sign-in
  window stays https-wide on purpose: Google sign-in can pass through other hosts (company single sign-on).
- From T-017: with `BMAC_TOKEN_STORE=memory` each command opens a fresh empty store, so a debug sign-in is lost
  between commands. Hold one `TokenStore` in Tauri state, built once from `Backend::from_env()`, and use it in every
  google and download command (move T-017's commands onto it). T-022 depends on this.
- From T-014 to T-016: `play::setup`/`terms`, `TermsConsent::from_user_action()`, `accept_terms`,
  `install::download_version` with its `Event`s and cancel flag. Release-only tests go in launcher-core, not
  src-tauri (the full gate fails on `cfg(not(debug_assertions))` there). Before reporting also run release clippy
  and release tests.
- Core API from T-013 to T-016. Tauri channels for streaming events: `tauri::ipc::Channel`.
- FLAG: terms acceptance needs an explicit user click (T-014). Upstream accepts silently; bmac does not.
- Blocking work runs on `tauri::async_runtime::spawn_blocking`.

## Log
