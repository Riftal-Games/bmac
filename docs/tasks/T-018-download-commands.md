---
id: T-018
title: Drive the Google Play download from Tauri commands
milestone: M3a
area: backend
status: todo
depends_on: [T-016]
e2e: false
paths:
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
- Core API from T-013 to T-016. Tauri channels for streaming events: `tauri::ipc::Channel`.
- FLAG: terms acceptance needs an explicit user click (T-014). Upstream accepts silently; bmac does not.
- Blocking work runs on `tauri::async_runtime::spawn_blocking`.

## Log
