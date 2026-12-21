---
id: T-047
title: Cut the remaining screen text to what the player acts on
milestone: M3b
area: ui
status: in_progress
depends_on: [T-046]
e2e: true
paths:
  - ui/src/**
  - e2e/specs/google-download.e2e.ts
---

## Goal
Every text left on screen says what the player needs to act on, and nothing more.

## Acceptance
- [ ] Download failures (downloadText.ts) are a short title and one line saying what to do; none names a folder,
      Application Support, "the account card" or bmac's internals. Every string changed or removed is listed in the
      Log, old and new.
- [ ] The terms dialog keeps Google's text, Not now and Accept, drops the marketing line, and its description is one
      short sentence. Consent tests pass with texts updated, never rules: only the Accept click calls
      `google_accept_terms`, with the raw content.
- [ ] `git grep -nEi "bmac (does not|never|couldn't)|application support|(versions|downloads) folder|copy path|developer preview" ui/src -- ':!*.test.*'`
      prints nothing (paste the output).
- [ ] `scripts/gate.sh fast` and `BMAC_WDIO_PORT=4465 scripts/gate.sh full` pass, with the spec's texts updated.

## Out of scope
- New screens or behaviour. Accessible names stay descriptive even where the visible text is short.

## Context
- Nasir at T-023 (2026-12-18): reassurance such as "bmac does not read your password", "never signs you up for
  marketing e-mails" or "Downloads are available…" reads as defensive. Keep errors with what to do, the reason a
  button is off, Google's terms text and accessible names (T-030's rule).
- Strings already rewritten by T-034, T-040 and T-042 need only a check.

## Log
- 2026-12-21 Main session, with Nasir's "carry on" and no wording from him: launch-file failures (`refused`,
  `check_failed`, `network`, `timed_out`, and any other kind a launch-file host can cause) must not name Google Play;
  say only what to do. The native split `split_config.arm64_v8a` shows as "Game" on the download card, like base.apk.
  Nasir can change either later.
