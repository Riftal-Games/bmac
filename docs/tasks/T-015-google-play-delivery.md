---
id: T-015
title: Ask Google Play for the download plan of a game version
milestone: M3a
area: backend
status: done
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
- [x] `cargo test -p launcher-core google::play::delivery` passes against `mockito` with protobuf fixtures: a plan
      with base and two splits; a response with no `appDeliveryData` (not owned, or version not offered); HTTP 401
      followed by one service-token refresh and a retry
- [x] The plan's `Debug` output shows file names, sizes and split ids, and no URL, cookie or signature value (test)
- [x] `bmac versions check` maps a version name to its code through the versiondb list (T-002) and refuses a name
      not in it (binary test)
- [x] With terms required and not accepted, `check` exits non-zero with the T-014 message (test)
- [x] `scripts/gate.sh fast` passes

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


- 2026-12-17 builder (backend-builder): `google::play::delivery::plan` runs `ready_session` (terms first, never
  accepts), GETs `delivery?doc=com.mojang.minecraftpe&ot=1&vc=<code>&fdcf=1&fdcf=2` with the toc cookie and no
  device-config token, and returns a `Plan` (base and split files with size, secret URL, `Digest::from_play`; the
  first download cookie as a secret; `http_origins()` only under the debug override). `bmac versions check <name>`.
  acceptTos answer moved into proto/play.rs.
- 2026-12-17 reviewer: PASS; every field matches Google-Play-API 873b957, the two `sha256` fields (base 19, split 9)
  match gplayapi-go b768db9 (MIT; for ADR-005). Fixes: split ids deduplicated case-insensitively (APFS); the total
  size uses checked addition; cookies with control characters refused; tests for split sha256, second cookie and no
  config token on delivery.
- Assumption to confirm at T-023: `signature` and `sha256` are base64 (either alphabet, padded or not) of the raw
  file digest: 32 bytes means SHA-256, 20 bytes SHA-1, anything else means a size check only.
- Size: about 1,050 lines (about 550 tests) against the 400-line rule. Accepted.
- 2026-12-17 merged as cbe70af via task-finish (rebase, full gate PASS, squash, push).
