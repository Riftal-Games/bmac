---
id: T-028
title: Keep the Google account in one Keychain item, so macOS asks at most once
milestone: M3a
area: backend
status: done
depends_on: [T-027]
e2e: false
paths:
  - crates/launcher-core/src/keychain/**
  - crates/launcher-core/src/google/**
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
  - src-tauri/src/**
  - e2e/keychain.ts
  - e2e/specs/google-download.e2e.ts
  - docs/decisions/ADR-006-google-play-client.md
---

## Goal
bmac keeps all of a Google account's values in a single Keychain item, so a build that is not yet trusted shows one
Keychain prompt, not one per value.

## Found at T-023 (2026-12-18)
`KeychainStore` writes each `Key` as its own generic-password item under service `games.riftal.bmac.google` (about
ten items). Items made by an unsigned dev build ask for access once per item from any other build, and every prompt
looks the same, so Nasir saw about ten identical prompts per launch. Signed dev builds (T-024) keep "Always Allow"
across rebuilds, but a new build identity still meant one prompt per item.

## Acceptance
- [x] `KeychainStore` stores one generic-password item: service `games.riftal.bmac.google`, one fixed account name.
      Its data is every stored key and value in a simple, versioned encoding (for example a format tag line, then
      `name=value` lines with values that cannot contain a newline, or a small JSON object), parsed strictly; an item
      it cannot parse is an error, not an empty store.
- [x] `TokenStore` is unchanged for callers (`get`, `set`, `delete` per `Key`). `set` and `delete` read, change and
      write the one item under a process-wide lock so two threads cannot lose each other's change. A `delete` of the
      last value removes the item.
- [x] `sign_out` deletes the item, and also any per-key items an older build left (service plus each
      `Key::name()`), reporting how many existed. No migration: old per-key items are never read; the user signs in
      again.
- [x] Values are never logged, and `Debug`/`Display` of every new type are redacted; errors name keys, never values.
- [x] Tests: the encoding round-trips every key; a value with a newline or `=` is handled or refused by design
      (state which); a corrupted item is an error; concurrent `set`s from two threads both survive (against a fake
      single-item backend, not the real Keychain); sign-out removes legacy items (fake backend).
- [x] The E2E Keychain check (`e2e/keychain.ts`) still compares the one item's `mdat`.
- [x] ADR-006's list of stored items says they live in one item, and adds `accepted_terms` (T-027).
- [x] `scripts/gate.sh fast`, release clippy and release tests pass.

## Context
- Hard rule 2: tests never touch the real Keychain. Put the item read/write behind a small trait so the logic is
  tested with a fake; the real `security-framework` calls stay a thin layer.
- Nasir's account will need one more sign-in after this merges (old items are ignored, then removed at sign-out).
  The Keychain item ACL lists the app that created it; a signed build that creates the item is never prompted.

## Log
- 2026-12-18 main session: opened from T-023 at Nasir's request ("Yes, start it").
- 2026-12-18 backend-builder: one generic-password item (service `games.riftal.bmac.google`, account `account`),
  data `bmac-google-items 1` then `name=value` lines, strict parse (errors name keys or line numbers, never values),
  line breaks refused before any Keychain access; one process-wide lock; sign-out removes the item without reading
  it plus legacy per-key items. Real Keychain calls behind a small `Items` trait; tests use a fake.
- 2026-12-18 reviewer: PASS. Fixes: the concurrency test now proves the lock is process-wide, zero reads on a refused
  value, `\r` in an item is corrupt, clearer sign-out wording, two doc comments.
- Not covered: each get/set/delete still reads the Keychain; with plain "Allow" (not "Always Allow") an untrusted
  build asks once per access.
- 2026-12-18 merged as 798a780 via task-finish (rebase, full gate with E2E PASS, squash, push).
