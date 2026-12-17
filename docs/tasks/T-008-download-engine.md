---
id: T-008
title: Download a file with progress, resume and integrity checks
milestone: M3a
area: backend
status: in_progress
depends_on: [T-002, S-6]
e2e: false
paths:
  - Cargo.toml
  - Cargo.lock
  - crates/launcher-core/Cargo.toml
  - crates/launcher-core/src/download/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/tests/download*.rs
---

## Goal
`launcher-core` has one download function: it streams a URL to `<file>.part` with optional extra headers (Play's
download cookie), reports progress, resumes with an HTTP `Range` request, checks the expected size and, where
ADR-006 says Play gives one, the hash, then renames to the final file.

## Acceptance
- [ ] `cargo test -p launcher-core download::` passes against `mockito`, covering: full download; resume from an
      existing `.part` (server answers 206); server ignores `Range` (answers 200, restart from zero); size mismatch;
      hash mismatch; cancel through a flag
- [ ] Progress callbacks are monotonic and the last one equals the expected size (test)
- [ ] A failed check deletes the `.part` file and returns an error naming the check, never the URL or a header value
      (test asserts the error text has no fixture URL, query string or cookie)
- [ ] Free disk space is checked before starting, against the expected size (test with an injected free-space value)
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- Google-specific requests (T-015). Parallel downloads. Choosing what to download (T-016).

## Context
- From S-6 (ADR-006): ureq drops the `Cookie` header on every redirect, so follow download redirects in bmac's own
  code and resend the cookie only to the same host. Extend `http.rs` for headers, 206 and 3xx statuses.
- Upstream compares no checksum (ADR-002 step 5, `[ui] googleapkdownloadtask.cpp:77-227`); this check is bmac's own.
- `AndroidAppDeliveryData.downloadSize` / `signature` and the same per split (`[gpa] proto/play_download.proto:63-90`).
  What `signature` encodes, and so which hash (if any) to check, is in ADR-006. If ADR-006 leaves it open, check
  size only and record the received `signature` length and decoding result (not its value) for T-023.
- Upstream sends user agent `AndroidDownloadManager/...` with the cookie (`[ui] googleapkdownloadtask.cpp:135-156`);
  take user agent and headers as parameters.
- HTTP client: `ureq` via `crates/launcher-core/src/http.rs` (T-002).

## Log
