---
id: T-149
title: Import a game version from APK files with bmac versions import
milestone: M3b
area: backend
status: done
depends_on: [T-146]
e2e: false
paths:
  - crates/launcher-core/src/version_import/**
  - crates/launcher-core/src/install/mod.rs
  - crates/launcher-cli/src/main.rs
  - crates/launcher-cli/tests/**
---

## Goal
`bmac versions import <apk>...` installs a game version from the base and split APK files the user already has, under
the rule Nasir sets for ADR-002's question 2.

## Acceptance
- [ ] The import follows Nasir's answer as ADR-002 records it; the report quotes the answer and names the test for it.
- [ ] If the answer asks for a licence check: before anything is written, the signed-in Google account must be offered
      the APK's version code by Google Play. No sign-in, a refusal and no connection each refuse the import with their
      own message. Tests against the mock Google.
- [ ] A base APK with its arm64 split installs the version the base manifest names; a missing arm64 split, files of
      two versions, and an APK of another app are refused by name. Tests with fixture APKs.
- [ ] The APK files are never changed or moved, and a failed import leaves nothing behind. Tests.
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- The app (T-150, T-151). Checking who signed the APK, unless Nasir asks for it.

## Context
- Blocked on ADR-002 question 2: import APKs never, only behind a Play licence check, or without one. The main
  session records his answer in ADR-002 before it unblocks this task. "Never" closes T-149, T-150 and T-151. Upstream allows it only behind the check (ADR-002, step 8).
- `apk::extract::extract_version` already takes a base with splits, checks the package and refuses an installed
  version. `delivery::plan` is what `bmac versions check` asks Google Play with today.
- Answered (Nasir, 2026-12-23): APKs import only after Google Play confirms that the signed-in account may download
  that version. The licence-check branch of the acceptance applies.
- T-146 left three safeguards of the shared import code without a test: the free-space refusal, the length checks of a
  byte copy, and the already-installed answer after a lost rename. Add them here, since this task changes that code.

## Log

Build (Opus 5.6), review (Fable 5.2): PASS twice, then one condition the reviewer asked for, checked by the main session. The answer it follows: APKs import only behind a Play licence check (ADR-002 question 2); test: without_google_plays_offer_nothing_is_written_and_the_reason_is_named. The check shows that the account may download the version code the manifest claims, not that the files are Google's: a changed APK passes. The offer has sizes and digests that could be compared; not built. versionCodeMajor is ignored. Not verified: real Google, a real APK, and that a real install_pack names itself so.
