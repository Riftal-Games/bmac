---
id: T-086
title: Fetch 1.26.0.2's libmaesdk.so from its arm64 split by ranged reads
milestone: M3b
area: backend
status: done
depends_on: [T-081, T-084, T-085]
e2e: false
paths:
  - crates/launcher-cli/tests/launch.rs
  - crates/launcher-core/src/launch/tests.rs
  - crates/launcher-core/src/launch_files/**
  - crates/launcher-core/src/launch/recipe.rs
  - crates/launcher-core/src/launch/mod.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/launch_files.rs
  - docs/upstream/client-cli.md
---

## Goal
With the player's signed-in Google account, bmac fetches only `lib/arm64-v8a/libmaesdk.so` from 1.26.0.2's
`config.arm64_v8a` split and places it where T-085's recipe looks, without installing 1.26.0.2.

## Acceptance
- [ ] `launch_files` fetches each recipe substitute that is missing or wrong: `delivery::plan` for its version code
      (972600002 for 1.26.0.2, in the recipe with a citation), the split `config.arm64_v8a` (a plan without it fails
      as a bad plan), T-084's `extract_entry` with the plan's URL, cookie and `http_origins`, then the recipe's size
      and sha256, then an atomic rename. While Google asks for terms it fails with `TermsNotAccepted` and sends no
      `acceptTos`. Tests with mockito: success, no split, wrong hash (nothing placed), terms required.
- [ ] The split is read by ranges only: in the success test no request lacks a `Range` header, and no version folder
      or other file of the split is written.
- [ ] `bmac launch-files fetch` fetches the substitutes after the public files. Signed out, it fetches the public
      files, then prints that a Google sign-in is needed for the rest and exits 1. Neither case prints a URL, cookie
      or token. CLI tests with the memory token store and its seed file.
- [ ] A missing or wrong launch file's refusal (`bmac launch --check`, `bmac launch`) says to run
      `bmac launch-files fetch` instead of pointing at the manual page. Tests.
- [ ] `scripts/gate.sh fast` passes. Live, run by the main session with Nasir's signed-in account: with the
      substitute moved aside on the real data folder, `just bmac launch-files fetch` puts it back; `shasum -a 256`
      gives `2f0c734b3596758303b5bc884c02cc85b659ac97a173470b4add83a757291c87`; report the bytes transferred.

## Out of scope
- Doing this inside a version download (T-087). Choosing the substitute release by a file check (ADR-013
  decision 2). Tauri and UI.

## Context
- ADR-015 decision 4: fetched with no extra prompt, only that library, checked by hash, no second version installed.
  Google Play's terms prompt is never accepted silently (STATUS, M3a decisions): the failure goes back to the
  caller, which shows the terms.
- Upstream's mod did the same read (latest-release.md, "What the public source does", step 5, version code
  972600002). The account risk is ADR-002's, accepted for M3a and again in ADR-015 decision 1.
- If Google Play serves a different build under 1.26.0.2, the hash refuses it (ADR-015, end of section 4).

## Log
- 2026-12-19 Main session: paths widened to launch/tests.rs and launcher-cli/tests/launch.rs (they assert the refusal text item 4 changes). Fix the `WrongBuild` doc ("not an arm64 ELF") here too.

## Result
Merged 55ec82a (2026-12-19), full gate PASS. `bmac launch-files fetch` places the public files, then asks Google Play
for 972600002's delivery plan and reads only `lib/arm64-v8a/libmaesdk.so` from `config.arm64_v8a` by ranged reads,
checks size and sha256 against the recipe, and renames it into `launch-files/substitutes/1.26.0.2/`. Signed out it
places the public files and exits 1 naming the sign-in; terms are surfaced, never accepted; linked substitute
folders are refused. Refusals now end with `run "bmac launch-files fetch"`. Live (main session, real account,
scratch data folder with the public files copied in): progress "libmaesdk.so: 100% of 6.6 MB", `ready` in 10 s,
sha256 2f0c734b…1c87 (matches); only the launch files were written. Follow-up: share the download user agent
duplicated in substitutes.rs and install/mod.rs.
