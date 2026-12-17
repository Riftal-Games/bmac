---
id: T-002
title: List upstream's arm64 game versions from the CLI
milestone: M3a
area: backend
status: done
depends_on: []
e2e: false
paths:
  - Cargo.toml
  - Cargo.lock
  - crates/launcher-core/Cargo.toml
  - crates/launcher-core/src/lib.rs
  - crates/launcher-core/src/http.rs
  - crates/launcher-core/src/endpoints.rs
  - crates/launcher-core/src/versiondb/**
  - crates/launcher-core/tests/versiondb*.rs
  - crates/launcher-cli/Cargo.toml
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
---

## Goal
`bmac versions remote` downloads upstream's `versions.arm64-v8a.json.min` and prints one line per version
(name, version code, beta flag). This is the thinnest end-to-end slice of M3a: network, parsing and CLI, no sign-in.

## Acceptance
- [x] `cargo test -p launcher-core versiondb::` passes, with parser tests for 3- and 4-element entries, an empty
      list, a malformed entry (error names the index, not the body) and a non-200 response from a `mockito` server
- [x] `cargo test -p launcher-cli` passes, including a test that runs the `bmac` binary with `BMAC_VERSIONDB_URL`
      pointed at a `mockito` server and checks the printed lines
- [x] `cargo run -p launcher-cli -- versions remote | tail -3` prints three real versions (paste the output)
- [x] `cargo run -p launcher-cli -- versions remote --json | head -c 200` prints a JSON array of
      `{ "name", "code", "beta" }` objects
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Filtering to versions that run on this Mac (T-003). Caching or an embedded fallback copy of the list.
- The newest version from Play's `details` call. Any Google endpoint.

## Context
- ADR-002 step 1: entries are `[versionCode, versionName, isBeta]` with an optional fourth "roll forward" value
  (`[ui] archivalversionlist.cpp:60-70,108-124`). Base URL: the macOS build uses
  `https://raw.githubusercontent.com/minecraft-linux/mcpelauncher-versiondb/HEAD` (`[mb] __main__.py:152-159`).
- Crates chosen here, reused by later tasks: `ureq` (blocking HTTP, rustls) and `mockito` (dev-dependency, local
  mock server). Every test talks to `mockito`; no test reaches the internet.
- `endpoints.rs` sets the pattern later Google tasks follow: an `Endpoints` struct passed into the logic, built by
  `Endpoints::from_env()`. Overrides such as `BMAC_VERSIONDB_URL` are read only when `cfg(debug_assertions)`;
  release builds always use the real URLs.
- `http.rs`: a shared agent with timeouts and a bmac user agent. Its error type must not include the request URL
  in `Display` or `Debug` (later tasks send tokens in URLs and headers).
- The versiondb repo has no licence file (`docs/upstream/licenses.md`): fetch it at run time, do not vendor it.
  Test fixtures are hand-written lists of a few entries.
- CLI subcommand group: `versions` (keep the existing `version` command).

## Log


- 2026-12-17 builder (backend-builder): `bmac versions remote [--json]` over a shared ureq client (`http.rs`, errors
  carry no URL, headers or body; 4 MiB and 60 s caps for small fetches). `BMAC_VERSIONDB_URL` applies only in debug
  builds. Tests use mockito only.
- 2026-12-17 security review (automated): version names reached the terminal unchecked. Fixed: names must match
  `[0-9A-Za-z][0-9A-Za-z.+-]{0,63}`; one bad name fails the whole list (all 414 real names pass).
- 2026-12-17 reviewer: PASS. Two fixes applied: the override rule is a parameter so debug tests cover both cases;
  `RemoteVersion` fields are private, so every instance passed the name check.
- 2026-12-17 merged as 5e94932 via task-finish (rebase, full gate PASS, squash, push).
- Follow-ups: CA roots (bundled webpki-roots, CDLA-Permissive-2.0) and proxy policy go to S-6 / ADR-006.
