---
id: T-084
title: Extract one entry of a remote zip by ranged reads
milestone: M3b
area: backend
status: done
depends_on: [T-083]
e2e: false
paths:
  - crates/launcher-core/src/apk/remote/**
  - crates/launcher-core/src/apk/mod.rs
---

## Goal
launcher-core can write one named entry of a remote zip to disk while transferring little more than that entry,
reading the end of central directory, the central directory, the entry's local header and its data by ranges.

## Acceptance
- [ ] `apk::remote::extract_entry(source, name, max_size, target, progress, cancel)` over a range-reading trait,
      with an implementation on T-083's `read_range`. It handles stored and deflated entries and refuses zip64, an
      encrypted entry, an entry over `max_size`, a central directory over 4 MiB, and a local header whose name differs
      from the central one. Tests with `apk::fixture` zips through an in-memory source.
- [ ] Transfer stays small: for a zip holding the entry and a 20 MB padding entry, the bytes read are at most the
      entry's compressed size plus 128 KiB (a test counts them).
- [ ] The entry goes to `<target>.part` and is renamed only once its uncompressed size is complete; any error or a
      cancel removes the `.part`, and a cancel ends with `Cancelled`. Tests.
- [ ] One test runs the HTTP source against mockito answering `Range` with `206`.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Which split and entry (T-086). Hash checks: the caller checks the result against the recipe.

## Context
- The split is untrusted input, as APKs are in apk/extract: no name or text from it goes into an error.
- `flate2` is a dependency already. ADR-015's table: the entry's transfer is "about 6.6 MB if stored uncompressed,
  not measured"; both methods must work.
- Progress counts uncompressed bytes written, so it ends at the entry's size.

## Log

## Result
Merged 9697d01 (2026-12-19), full gate PASS. `apk::remote::extract_entry(source, name, max_size, target, progress,
cancel)` over a `RangeSource` trait, with `HttpSource` on `download::read_range`: one 1-byte read for the size, the
last 64 KiB for the end record (and usually the directory), then the entry in 1 MiB reads. Central directory capped
at 4 MiB; zip64, multi-disk, encrypted, other methods, mismatched local headers and leftover directory bytes refused;
data descriptors (bit 3) take sizes and CRC from the directory; CRC and size checked before the rename; the `.part`
is removed on every error and on cancel. Not yet wired to the CLI (T-086); real-split transfer size unmeasured.
