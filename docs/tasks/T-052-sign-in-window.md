---
id: T-052
title: Show the game's Microsoft sign-in in a bmac-owned window
milestone: M4
area: backend
status: done
depends_on: [T-050]
e2e: false
paths:
  - crates/signin-window/**
  - Cargo.toml
  - Cargo.lock
---

## Goal
When the player clicks "Sign in" in the game, a bmac window opens with Microsoft's sign-in page, and the result goes
back to the game. Today the game fails with "Llama (0x80070057)" because no `mcpelauncher-webview` helper exists
(log: "mcpelauncher-webview not found", Nasir's test on 2026-12-19). ADR-003 option A.

## Acceptance
- [ ] A Rust binary crate builds an executable named `mcpelauncher-webview` that meets ADR-003's list "What a
      bmac-owned UI must implement (option A)": argv start URL and end prefix, WKWebView (wry), end prefix caught
      without loading it, the full end URL written once to stdout then exit 0, non-zero exit on close or error, short
      stderr, window in front of the game. Unit tests cover the URL matching and the exit rules.
- [ ] The end URL is never logged, stored or printed anywhere but that one stdout write; no script reads form fields.
- [ ] With T-050's engine build and the helper placed where the client looks (record how), clicking "Sign in" in
      1.26.71.1 opens the window on Microsoft's page where the email is entered (main session's Deskward
      screenshot). Closing the window returns the game to a sign-in error, not a hang.
- [ ] Nasir completes a sign-in by hand; the game reports the result (signed in, or the exact error).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Where XAL keeps its tokens and the Keychain question (ADR-003 decision 3; a follow-up spike).
- Bundling the helper into the release app (M6); wiring into the Play button (M1).

## Rules
- Never type, read or store credentials (hard rule 2). The agent stops at the email page; Nasir types.
- Passkeys: allow WKWebView's default behaviour; record what Microsoft's page does.

## Context
- ADR-003 and docs/upstream/xbox-sign-in.md (protocol, sources), ADR-014, T-050 (engine build).

## Log
- 2026-12-19 Live on 1.26.71.1 (windowed): "Sign in now" opened the window in front of the game, on Microsoft's
  email page; Nasir signed in; the game showed the gamertag, Social, Realms and Marketplace, and joined CubeCraft.
  The client finds the helper beside `mcpelauncher-client` first, then on `PATH`. Passkeys were not tried.
- 2026-12-19 Review PASS; fixed before merge: the end-prefix matcher compares bytes (a multi-byte character at the
  scheme boundary panicked), and the stdout line is capped at PIPE_BUF (512) so the write is atomic.
- 2026-12-19 Nasir: go ahead; build the sign-in window now.

## Result
Merged 6049472 (2026-12-19), full gate PASS. `crates/signin-window` builds `mcpelauncher-webview`; on 1.26.71.1 it
opened from the game's "Sign in now", Nasir signed in, and the game joined CubeCraft. Carried to T-054: placing the
helper beside the client in bmac's engine install, and the live checks still open (cancel from the game, full
screen, passkeys, a real result against the 512-byte cap).
