---
id: T-015
title: Ask Google Play for the download plan of a game version
milestone: M3a
area: backend
status: in_progress
depends_on: [T-002, T-014]
e2e: false
paths:
  - crates/launcher-cli/tests/**
  - crates/launcher-core/src/http.rs
  - crates/launcher-core/src/google/play/**
  - crates/launcher-core/src/google/proto/**
  - crates/launcher-core/src/google/mod.rs
  - crates/launcher-core/tests/google_play*.rs
  - crates/launcher-core/tests/fixtures/google/**
  - crates/launcher-cli/src/**
---

## Goal
`launcher-core` calls `delivery` for `com.mojang.minecraftpe` at a version code and returns a typed plan: base APK,
split APKs, download cookie, and each file's size and `signature`. `bmac versions check <versionName>` prints
`licensed: yes, 1 base + N splits, <total MB>` or why not.

## Acceptance
- [ ] `cargo test -p launcher-core google::play::delivery` passes against `mockito` with protobuf fixtures: a plan
      with base and two splits; a response with no `appDeliveryData` (not owned, or version not offered); HTTP 401
      followed by one service-token refresh and a retry
- [ ] The plan's `Debug` output shows file names, sizes and split ids, and no URL, cookie or signature value (test)
- [ ] `bmac versions check` maps a version name to its code through the versiondb list (T-002) and refuses a name
      not in it (binary test)
- [ ] With terms required and not accepted, `check` exits non-zero with the T-014 message (test)
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- Downloading the files (T-008, T-016). `details` and `purchase` calls.

## Context
- From T-014: call `play::ready()` before `details`/`delivery`; it fails with `TermsNotAccepted` and the message
  `Google Play terms not accepted: run "bmac google terms" to read them`. Never accept terms here. The acceptTos
  answer is decoded by a local message in play/mod.rs; move it into proto/play.rs. CLI binary tests can seed the
  memory store with `BMAC_TOKEN_STORE_SEED` (debug only). Tests needing the plain-http mock are
  `#[cfg(debug_assertions)]`; also run release clippy and release tests before reporting. Check every proto field
  against Google-Play-API at 873b957 (fetch the file; don't rely on memory).
- From T-008: `download::Download::http_origins` lists plain-http origins allowed in debug builds only; pass the
  mock server's origin from `Endpoints` when the Google endpoint override is active.
- ADR-002 steps 4 and 5: a delivery answer with a URL is what upstream calls a "verified licence"
  (`[ui] googleplayapi.cpp:176-183`). `[gpa] lib/playapi/api.cpp:195-220` (query fields), `proto/play_download.proto:63-94`.
  Apache-2.0: read for behaviour, write fresh Rust (subject to ADR-005).
- Record in the task log what the fixture shape assumes about `signature` (from ADR-006); T-023 checks it against a
  real answer.

## Log
