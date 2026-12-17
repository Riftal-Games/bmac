---
id: T-011
title: Build the Android device profile bmac presents to Google Play
milestone: M3a
area: backend
status: done
depends_on: [S-6, T-009]
e2e: false
paths:
  - Cargo.toml
  - Cargo.lock
  - crates/launcher-core/Cargo.toml
  - crates/launcher-core/src/google/device/**
  - crates/launcher-core/src/google/proto/**
  - crates/launcher-core/src/google/mod.rs
  - crates/launcher-core/src/lib.rs
---

## Goal
`launcher-core` has one fixed Android device profile (the one ADR-006 names) that produces the
`DeviceConfigurationProto`, the checkin build fields and the Finsky and checkin user agents. It sends no device ids
(no MAC, serial or MEID; logging id 0), like the shipped upstream launcher (ADR-006, confirmed by Nasir 2026-12-17).

## Acceptance
- [x] `cargo test -p launcher-core google::device` passes, including a test that the encoded
      `DeviceConfigurationProto` decodes back with `arm64-v8a` in `nativePlatform` and the GL ES version ADR-006 gives
- [x] The checkin build fields carry no MAC, serial or MEID and logging id 0: a test decodes the encoded request
      and checks those fields are absent or 0
- [x] The Finsky user agent string matches the format in ADR-006 (test with the expected string)
- [x] No value in the profile comes from a GPL-3.0 file; the profile's source file names its origin and licence
      in one comment line
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Any network call (T-012, T-013). More than one profile, or a user-editable profile.

## Context
- ADR-002 step 3; `[gpa] lib/playapi/device_info.cpp:145-217,276-321` and `[gpa] proto/play_device_config.proto`,
  `proto/gsf.proto` (Apache-2.0). ADR-006 decides the profile values and protobuf approach. Write fresh Rust,
  subject to ADR-005.
- Play returns the arm64 split only if the profile lists `arm64-v8a`. Without it `delivery` gives no usable native
  libraries for this Mac.
- Presenting a made-up Android device to Google is the account and terms risk in ADR-002 question 1.

## Log


- 2026-12-17 builder (backend-builder): hand-written prost structs (`google/proto`, no build.rs), the fixed
  Google-Play-API default profile with arm64-v8a only (`google/device`: SDK 36, GL ES 0x30002, 46 libraries,
  150 features, 139 locales), Finsky and check-in user agents, `PROFILE_VERSION = 1`. Origin lines name
  Google-Play-API 873b957, Apache-2.0, subject to ADR-005. New crates: prost 0.14.6, prost-derive, itertools, either.
- 2026-12-17 reviewer: PASS; every field number and list entry matches upstream. Fixes: the check-in request's
  top-level fields must be exactly {4, 6, 7, 12, 18, 22}, so no id field can be added unnoticed; wire tags tested
  with an independent struct.
- 2026-12-17 merged as baa97f0 via task-finish (rebase, full gate PASS, squash, push).
- For T-012: add `version` [14] = 3, `fragment` [20] = 0, `lastCheckinMsec`, the event and account cookies; let
  `google/auth` read locale, SDK and country from the profile instead of hardcoding them.
