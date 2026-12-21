---
id: T-047
title: Cut the remaining screen text to what the player acts on
milestone: M3b
area: ui
status: done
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
- [ ] `git grep -nEi "bmac (does not|never|couldn't)|application support|(versions|downloads) folder|copy path|developer preview" -- ui/src ':!*.test.*'`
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
- 2026-12-21 Builder (24f55cc, a8e470b): the UI can't tell a launch-file failure from a Google one (the failed event
  carries only `kind`), so the kinds a launch-file host can cause got neutral texts; no backend fields. Strings, old
  → new:
  - downloadText.ts `downloadFailures` (title / body):
    - no_space body: "Free up some space on this Mac, then retry." → "Free up space on this Mac, then retry."
    - network: "Couldn't reach Google Play" / "Check your internet connection, then retry. The download picks up where
      it stopped." → "Connection problem" / "Check your internet connection, then retry."
    - timed_out title: "Google Play took too long" → "The download took too long"
    - check_failed: "A downloaded file didn't check out" / "A file wasn't the one Google Play described, so bmac
      didn't use it. Retry to download it again." → "A file didn't download correctly" / "Retry the download."
    - terms_not_accepted, terms_changed body: "Review and accept Google Play's terms, then download again." → "Accept
      Google Play's terms, then retry."
    - not_signed_in body: "bmac has no usable account token. Sign out, sign in with Google again, then retry." →
      "Sign out, sign in again, then retry."
    - not_offered body: "This account may not own Minecraft, or Google Play no longer offers this version to it." →
      "Sign in with the Google account that owns the game."
    - refused: "Google Play refused the download" / "Try again later, or sign out and sign in again." → "The download
      was refused" / "Retry later."
    - store body: "bmac couldn't read the account token from the macOS Keychain. If a Keychain prompt appeared, allow
      it, then retry." → "If a Keychain prompt appears, allow it, then retry."
    - unknown_version body: "Refresh the version list and pick another version." → "Choose another version."
    - bad_name: "bmac can't use this version name" / "Pick another version from the list." → "This version name
      can't be used" / "Choose another version."
    - already_installed body: "It's already in bmac's versions folder, so nothing was downloaded." → "Press Play to
      start it."
    - busy body: "bmac downloads one version at a time. Wait for the other download to finish, then retry." → "Wait
      for it to finish, then retry."
    - disk body: "bmac couldn't read this Mac's free space or a file it had just downloaded. Retry in a moment." →
      "Retry in a moment."
    - folder_unwritable body: "bmac couldn't write to its folder in Application Support. Restart your Mac, then
      retry." → "Restart your Mac, then retry."
    - unusable: "Google Play sent something bmac can't use" / "Retry in a moment. If it keeps happening, this version
      may not download yet." → "The download can't be used" / "Retry in a moment."
    - internal, cancelled, window, unknown body: "Something unexpected went wrong. Retry the download." → "Retry the
      download."
    - forbidden body: "Downloads start from bmac's main window only." → "Download from the main window."
    - not_checked_in: unchanged.
  - downloadText.ts `fileLabel`: "split_config.arm64_v8a" → "Game".
  - profileText.ts `downloadFailureLines` refused: "Google Play refused the download. Try again later." → "Couldn't
    download. Try again later."
  - PlayTerms.tsx: description "Google asks you to accept the Google Play Terms of Service before you can download." →
    "Read them, then accept to download."; changed-terms notice "These are the new terms. Read them, then accept again
    if you agree." → "Read the new terms, then accept again."; unshowable "bmac couldn't show Google's terms, so they
    can't be accepted here." → "Couldn't show Google's terms, so they can't be accepted."; loading "Fetching the new
    terms from Google…" → "Loading Google's terms…". Google's text, Not now, Accept and the title unchanged.
  - playText.ts `playFailures`: store "bmac couldn't read the account token from the macOS Keychain. If a Keychain
    prompt appeared, allow it." → "If a Keychain prompt appears, allow it, then try again."; not_signed_in "bmac has
    no usable account token for Google Play. Sign out, then sign in again." → "Sign out, then sign in again.";
    unusable "Google Play sent an answer bmac can't read. Try again in a moment." → "Google Play sent an answer that
    can't be used. Try again in a moment."
- 2026-12-21 Acceptance 3's grep failed as written (`fatal: unable to resolve revision: ui/src`); `--` now precedes
  the paths. Run that way it prints nothing (exit 1). Before the change it matched 6 lines.
- 2026-12-21 Review PASS. Nits taken in a8e470b (Keychain step when no prompt appears, "Connection problem" so the
  announcement doesn't repeat itself, doc wording). Not taken: `downloadFailures[*].body` is never rendered (only the
  title reaches the announcement; the header shows profileText's lines). Builder's and reviewer's full gates passed
  (3 spec files; the card's labels were ["Game","Other files"]); the merge's full gate is the E2E proof.
- 2026-12-21 Merged as b2e0111 (full gate PASS, 3 spec files; card labels ["Game","Other files"]). 492 UI tests.
