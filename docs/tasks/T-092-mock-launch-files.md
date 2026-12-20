---
id: T-092
title: Serve fixture launch files and 1.26.0.2's split from the E2E mock
milestone: M3b
area: infra
status: in_progress
depends_on: [T-087]
e2e: false
paths:
  - crates/launcher-core/examples/mock_google.rs
---

## Goal
mock_google answers everything a download of the newest mock version now asks for, launch files included, with
fixtures only, so the E2E specs can run the whole download against it.

## Acceptance
- [ ] It serves a PlayFab-like zip, a graphics zip with the four `mvk-angle` names, and a mod file, all fixtures (no
      real library). `GET /__mock/launch-sources` returns a `BMAC_LAUNCH_SOURCES` file for them and
      `GET /__mock/launch-hashes` the `BMAC_LAUNCH_HASHES` lines for the files they yield; neither is logged.
- [ ] `delivery` for version code 972600002 offers a split `config.arm64_v8a` whose zip holds a fixture
      `lib/arm64-v8a/libmaesdk.so` and a 20 MB padding entry. `/apk/` answers `Range` with `206` and logs each request
      with its range.
- [ ] A test in the example runs launcher-core's download of the newest version against the mock: the launch files
      land with the served hashes, the split is read by ranges totalling under 1 MB, and no request goes to another
      host.
- [ ] The existing mock tests still pass, and `scripts/gate.sh fast` passes.

## Out of scope
- wdio and the specs (T-093).

## Context
- The mock's rules stay: 127.0.0.1 only, other hosts refused and recorded as foreign, no game file and no real token.
- `apk::fixture::zip_entries` builds the zips. The mod and libmaesdk fixtures only need to pass the hash check
  through `BMAC_LAUNCH_HASHES`.

## Log
