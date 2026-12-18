---
id: T-027
title: Remember the terms the user accepted, so Google's repeated terms don't block downloads
milestone: M3a
area: backend
status: done
depends_on: [T-022]
e2e: true
paths:
  - crates/launcher-core/src/google/play/**
  - crates/launcher-core/src/google/mod.rs
  - crates/launcher-core/src/google/checkin/**
  - crates/launcher-core/src/keychain/**
  - crates/launcher-core/examples/mock_google.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/**
  - src-tauri/src/**
  - e2e/specs/google-download.e2e.ts
  - docs/upstream/google-play.md
---

## Goal
After the user accepts Google Play's terms once, downloads work, even though Google keeps returning the same
`tosContent` and `tosToken` in every `toc`. If Google ever returns different terms, the user is asked again.

## Found at T-023 (2026-12-18)
Nasir signed in and clicked Accept. `acceptTos` succeeded (the card showed "Google Play's terms accepted"), but the
download failed with `terms_not_accepted`, and T-021's re-read reopened the terms screen: an endless loop, with
one `acceptTos` sent per click. The real `toc` keeps returning the terms ("By using Google Play, you agree to the
Google Play Terms of Service (link)") after acceptance. `ready_session` treats any `Required` toc as not accepted.
Upstream `[ui]` never re-checks the terms after accepting and only runs setup when `toc_cookie` or
`device_config_token` is empty (docs/upstream/google-play.md, steps 4 and R5), so it never meets this. T-022's mock
cleared the terms after acceptance, so E2E passed.

## Acceptance
- [x] On `Acceptance::Accepted`, launcher-core stores `Key::AcceptedTerms`: a SHA-256 hex of the exact raw content
      accepted (not a secret, but kept with the account's other items). It is in `Key::ALL` (sign-out deletes it)
      and `Key::CHECKIN` (a fresh check-in drops it, like `toc_cookie`).
- [x] `terms()` (so `setup`, `ready`, `accept_shown_terms`, delivery) reports `NotRequired` when the toc's terms are
      `Required` with content whose hash equals the stored one; different content stays `Required`. Tests: same
      terms after accept → download plan proceeds with zero further `acceptTos`; changed terms → `Required` and
      `TermsNotAccepted`; sign-out and fresh check-in clear it.
- [x] Nothing else records an acceptance: the hash is written only after a successful `acceptTos` from
      `accept_shown_terms` (source-scan or unit test).
- [x] The mock keeps returning the same terms after `acceptTos`, as Google does; the E2E spec still sees
      `acceptTos` 0 before Accept and 1 after, and the download finishes. A mock mode or test also covers changed
      terms after acceptance (the terms screen reappears).
- [x] `bmac google terms` shows "accepted" (not the terms) when the stored hash matches.
- [x] docs/upstream/google-play.md records the finding (toc repeats terms after acceptance; no values).
- [x] `scripts/gate.sh fast`, release clippy and release tests pass; `BMAC_WDIO_PORT=4465 scripts/gate.sh full` passes.

## Context
- Consent (ADR-002): the user still accepts with an explicit click; this only remembers which text they accepted.
  Never mark terms accepted without a successful `acceptTos` that followed a `TermsConsent`.
- The UI needs no change: `google_setup` will return `not_required` and the download proceeds.

## Log
- 2026-12-18 main session: opened from T-023's first real run.
- 2026-12-18 backend-builder: `Key::AcceptedTerms` (SHA-256 hex of the accepted raw content), written only in
  `accept_shown_terms` after consent and a confirmed `acceptTosResponse`; `terms()` treats matching terms as
  `NotRequired`; in `Key::ALL` and `Key::CHECKIN`. Mock repeats its terms after acceptance and can change them
  (`POST /__mock/change-terms`); E2E covers both. The new tests failed before the fix (unit, mock and E2E).
- 2026-12-18 reviewer: PASS; 8 of 10 mutations caught, the other two change no behaviour. Open for the next real run:
  Nasir's account already accepted on Google but has no stored hash, so he clicks Accept once more. If Google answers
  that without `acceptTosResponse`, record it in docs/upstream and open a follow-up; never treat a missing response
  as acceptance.
- Follow-up: ADR-006's list of stored items lacks `accepted_terms`.
- 2026-12-18 merged as f73ad37 via task-finish (rebase, full gate with E2E PASS: 8 passing, 1 skipped, squash, push).
