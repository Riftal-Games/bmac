---
id: T-109
title: Unpack an untrusted world or pack archive into a temp folder within limits
milestone: M5
area: backend
status: in_progress
depends_on: [T-101]
e2e: false
paths:
  - crates/launcher-core/src/content/**
  - crates/launcher-core/src/apk/extract/mod.rs
  - crates/launcher-core/src/apk/extract/name.rs
---

## Goal
launcher-core can unpack a user's `.mcworld`/`.mcpack`-style zip into a fresh temp folder beside a profile's game
data, refusing anything that could write outside it or fill the disk; the imports (T-110 to T-112) build on it.

## Acceptance
- [ ] `cargo test -p launcher-core content::archive` passes. Every entry name goes through `apk::extract::name::check`
      (made `pub(crate)`), so absolute names, `..`, `.` and empty components, backslashes, control characters and
      over-long names are refused before anything is written; two entries that land on one file, compared without
      case as APFS does, are refused. A test for each, with zips built in the test.
- [ ] Symbolic-link entries (Unix mode), encrypted entries, and compression other than stored or deflate are refused.
      `__MACOSX/` entries and `.DS_Store` files are skipped. Tests.
- [ ] Limits, from a `Limits` with defaults of 100,000 entries, 1 GiB per file and 4 GiB in all, counted from the bytes
      actually written, not the sizes the zip declares (test: an entry that inflates past its declared size is stopped
      at the cap and refused).
- [ ] The temp folder is `<profile data folder>/.import-<random>/`, outside `games/`, so the game never sees a half
      unpacked folder; it is removed on any error, and leftover `.import-*` folders are removed by the next unpack (a
      failure to remove them does not fail it). A linked profile data folder is refused. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- Deciding what an archive is or where it goes (T-110 to T-112). A CLI command: this is a building block, reached from
  `bmac content import` once T-110 merges.

## Context
- Reuse the `zip` crate as launcher-core already does (workspace: zip 9.9, stored and deflate only, ADR-006 decision 3).
  Model on apk/extract/mod.rs: check every entry before writing, write into a temp folder, count bytes.
- The temp folder must be on the same volume as `games/com.mojang/` so the import can `rename` it into place in one
  step; the profile data folder is its grandparent, so it is.
- The random suffix: read 8 bytes from `/dev/urandom` (no new crate; the workspace forbids `unsafe`).
- Add zip builders for tests to a `content::fixture` module behind the existing `fixtures` feature, so the CLI tests
  of T-110 to T-113 can make tiny worlds and packs too. Fixtures are made at test time; no game content in the repo.

## Log
