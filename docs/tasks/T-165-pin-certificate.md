---
id: T-165
title: Accept APK files signed with Minecraft's certificate
milestone: M3b
area: backend
status: done
depends_on: [T-164]
e2e: false
paths:
  - crates/launcher-core/src/version_import/genuine.rs
  - crates/launcher-core/src/version_import/tests/genuine.rs
---

## Goal
`MINECRAFT_CERTIFICATES` holds the certificate of the genuine game, so that `bmac versions import` takes genuine APK
files. Until then it is empty and every APK is refused.

## Acceptance
- [ ] The value is what `bmac apk info` prints as `signer` for a base APK that bmac itself downloaded from Google Play,
      and Google's `apksigner verify --print-certs` prints the same (both outputs in the report).
- [ ] That base APK passes the check in a release build, and a copy with one byte changed is refused. The report says
      how long the check took.
- [ ] `scripts/gate.sh fast` passes.

## Context
- Nasir downloaded one with bmac on 2026-12-24: the base APK of 1.26.71.1. It is signed with v2 and v3, RSA 2048, by
  one certificate of Mojang AB; bmac and `apksigner` 36.0.0 print the same SHA-256. The file never goes into the repo.
- The same file settles T-151's open point about `split_install_pack.apk`, if that split is among the finished ones.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS. The value comes from the base APK Nasir downloaded; bmac, apksigner and a script of the reviewer's own agree on it. In a release build that file passes the import's check in about 15 ms and stops at the licence question; copies with one bit changed and the same file signed by another key are refused. Not checked: the splits' certificate, other game versions, an import past the licence check.
