---
id: T-083
title: Read a byte range of a remote file under the download rules
milestone: M3b
area: backend
status: done
depends_on: [T-079]
e2e: false
paths:
  - crates/launcher-core/src/download/**
---

## Goal
launcher-core can read exactly bytes `[start, start + len)` of a remote file, with the same redirect, header, host
and https rules as a whole-file download, and learn the file's total size.

## Acceptance
- [ ] `download::read_range` returns the bytes asked for and the total from `Content-Range`. It refuses a `200`
      (a server ignoring `Range` would send the whole file) without reading its body, a `Content-Range` other than the
      one asked for, and a short body. Tests with mockito.
- [ ] Redirects follow `download`'s rules: the caller's headers (Play's cookie) only while the origin stays the first
      URL's, T-079's host list when given, https only except debug-only `http_origins`. Share the redirect loop with
      `fetch` rather than copying it. Tests.
- [ ] Errors hold no URL, header or body text (existing no-leak assertions).
- [ ] `cargo test -p launcher-core download::` passes, the existing whole-file tests unchanged, and
      `scripts/gate.sh fast` passes.

## Out of scope
- Reading a zip over ranges (T-084). Retrying a failed range (the caller retries).

## Context
- ADR-015 decision 4: `libmaesdk.so` comes from 1.26.0.2's native split by ranged reads, as upstream's mod does
  (latest-release.md, "What the public source does", step 5, with the download cookie).
- download/mod.rs's `check_content_range` covers only `bytes <offset>-<size - 1>/<size>`; a bounded range needs its
  own check.

## Log

## Result
Merged 542e8a2 (2026-12-19), full gate PASS (second run; the first failed unrelated E2E specs under load ~21).
`download::read_range(http, &Remote, start, len, cancel) -> RangeRead { bytes, total }` shares the redirect loop
(`follow`) with whole-file downloads. Strict Content-Range (no `*`, no leading zeros), refuses a 200 unread, stops a
long body within one 64 KiB read past len. New `DownloadError::InvalidRange` for empty or overflowing ranges.
