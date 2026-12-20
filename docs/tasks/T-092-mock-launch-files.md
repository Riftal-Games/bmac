---
id: T-092
title: Serve fixture launch files and 1.26.0.2's split from the E2E mock
milestone: M3b
area: infra
status: done
depends_on: [T-087]
e2e: false
paths:
  - crates/launcher-core/examples/mock_google.rs
---

## Goal
mock_google answers everything a download of the newest mock version now asks for, launch files included, with
fixtures only, so the E2E specs can run the whole download against it.

## Acceptance
- [x] It serves a PlayFab-like zip, a graphics zip with the four `mvk-angle` names, and a mod file, all fixtures (no
      real library). `GET /__mock/launch-sources` returns a `BMAC_LAUNCH_SOURCES` file for them and
      `GET /__mock/launch-hashes` the `BMAC_LAUNCH_HASHES` lines for the files they yield; neither is logged.
- [x] `delivery` for version code 972600002 offers a split `config.arm64_v8a` whose zip holds a fixture
      `lib/arm64-v8a/libmaesdk.so` and a 20 MB padding entry. `/apk/` answers `Range` with `206` and logs each request
      with its range.
- [x] A test in the example runs launcher-core's download of the newest version against the mock: the launch files
      land with the served hashes, the split is read by ranges totalling under 1 MB, and no request goes to another
      host.
- [x] The existing mock tests still pass, and `scripts/gate.sh fast` passes.

## Out of scope
- wdio and the specs (T-093).

## Context
- The mock's rules stay: 127.0.0.1 only, other hosts refused and recorded as foreign, no game file and no real token.
- `apk::fixture::zip_entries` builds the zips. The mod and libmaesdk fixtures only need to pass the hash check
  through `BMAC_LAUNCH_HASHES`.

## Log
- 2026-12-21 Builder: fixture PlayFab zip, graphics zip (the four `mvk-angle` names) and mod under `/launch-files/`;
  `/__mock/launch-sources` and `/__mock/launch-hashes` (not logged, refused for another host); 1.26.0.2's split is
  stored (not deflated) so its 20 MiB padding is real; `/apk/` answers ranges with 206 and logs them. The download
  test runs `install::make_ready` in a child process with the env wdio gives the app (`set_var` is unsafe).
  Review PASS. Notes left: a reversed range gets 416 rather than RFC 9110's 200; the foreign-host test covers only
  `/__mock/launch-sources` (all routes share the same guard); the child check reads libtest's "1 passed" summary.

## Result
Merged 0fa29fb (2026-12-21), full gate PASS. The split was read by 4 ranges, 65,670 bytes of 20,972,344; the 7
placed files match the served hashes; no foreign request. Mock startup stays near 0.3 s of CPU in a debug build.
