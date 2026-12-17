---
id: T-011
title: Build the Android device profile bmac presents to Google Play
milestone: M3a
area: backend
status: in_progress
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
- [ ] `cargo test -p launcher-core google::device` passes, including a test that the encoded
      `DeviceConfigurationProto` decodes back with `arm64-v8a` in `nativePlatform` and the GL ES version ADR-006 gives
- [ ] The checkin build fields carry no MAC, serial or MEID and logging id 0: a test decodes the encoded request
      and checks those fields are absent or 0
- [ ] The Finsky user agent string matches the format in ADR-006 (test with the expected string)
- [ ] No value in the profile comes from a GPL-3.0 file; the profile's source file names its origin and licence
      in one comment line
- [ ] `scripts/gate.sh fast` passes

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
