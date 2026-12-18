---
id: T-023
title: Record Nasir's manual Google Play download check
milestone: M3a
area: docs
status: done
depends_on: [T-022]
e2e: false
paths:
  - docs/manual/M3a-google-download.md
  - docs/upstream/google-play.md
---

## Goal
Nasir signs in with his own Google account in the bmac window, accepts or declines Google Play's terms himself,
and downloads one game version (1.21.72.01 or another at or below 1.21.73). The agent writes the checklist first,
then records what Nasir reports. This is the only task in M3a that contacts Google.

## Acceptance
(Checks 1 to 4 are performed by Nasir; the agent pastes what he reports, with personal paths replaced by `<data dir>`.)
- [x] 1. In `just dev`, "Sign in with Google" opens Google's page; after Nasir signs in, the app shows "signed in"
      and the sign-in window closes by itself. ADR-007's open point (WKWebView accepted by Google or not) is answered
- [x] 2. Whether Google asked for terms acceptance is recorded; if it did, Nasir clicked Accept himself
- [x] 3. The download finishes; `ls "<data dir>/versions/<name>/lib/arm64-v8a/libminecraftpe.so"
      "<data dir>/versions/<name>/AndroidManifest.xml"` and `ls "<data dir>/versions/<name>/assets" | head -5` are pasted
- [x] 4. `security find-generic-password -s <bmac google service>` (no `-w`) finds the item; the app's terminal output
      for the session has no token: `grep -cE 'oauth_token=|aas_et/|ya29\.' <saved output>` prints 0
- [x] 5. `docs/upstream/google-play.md` records what Play returned, without values: base and split count, whether
      sizes matched, what `signature` decoded to (length and kind) and whether the hash check ran and passed

## Out of scope
- Launching the game (S-1 launch step, then M1): Nasir sets `BMAC_GAME_DIR` to the new folder in `.env.local`.
- Any agent typing, reading or storing credentials (hard rule 2). Agents never run `google sign-in`.

## Context
- If Google shows "This browser or app may not be secure" or similar, stop and report what it showed; Nasir decides
  then (2026-12-17). S-7's one page load showed the normal sign-in page.
- Dev builds are signed with Nasir's own development identity when `BMAC_SIGN_IDENTITY` is set in `.env.local`
  (T-024), so the Keychain asks only once. Without it, expect a prompt after each rebuild; record what happens.
- Version to download: 1.21.72.01 (Nasir, 2026-12-17).
- Before this task, M3a has never contacted Google; every earlier test used `mockito` or the T-022 mock.
- The checklist in `docs/manual/M3a-google-download.md` lists the exact steps and what to paste back, and how to
  undo: `bmac google sign-out`, then remove the "Android" device from the Google account's device list if wanted.
- Known upstream failures to watch for: "MissingDroidGuard" and accounts needing a parent's approval
  (ADR-002 option C, `[wiki] /troubleshooting/`). If one happens, record it and stop; do not retry in a loop.
- From T-020: if Google asks for terms, record whether its `tosContent` is HTML, plain text or mixed (shape only,
  not the text), and whether the screen showed every word. If words were lost, add a follow-up for a "show the exact
  text Google sent" view before accepting.
- No personal paths, e-mails or machine names in the recorded output (CLAUDE.md).

## Log
- 2026-12-18 main session: checklist written in docs/manual/M3a-google-download.md; waiting on Nasir.
- 2026-12-18 Nasir, first run: sign-in worked, the window closed by itself, and the account showed signed in (ADR-007's
  open point: Google accepted the WKWebView window). Google asked for terms: plain text, one sentence with a link,
  shown complete. Accept succeeded, but the download failed with terms_not_accepted and the terms screen reopened,
  in a loop. Paused for T-027.
- 2026-12-18 main session: T-027 merged (f73ad37); resumed.
- 2026-12-18 second run, after T-027 and with dev builds signed (`BMAC_SIGN_IDENTITY`, T-024): Keychain prompts came
  once per stored item from the unsigned builds' items (about ten identical prompts); Nasir deleted bmac's items and
  signed in again, after which the signed app created its own items (T-028 folds them into one item). Accepted the
  terms once; the download finished.
- Play returned a base APK and 11 splits: `split_config.arm64_v8a` (75 MB), eight language splits (17-41 KB),
  `split_config.xxhdpi` (95 KB) and `split_install_pack` (677 MB). Every file reached its expected size (the UI
  showed each total). The digest check ran in launcher-core for files with a Play digest; which kind each file had
  was not logged.
- Checks run by the main session afterwards (paths shortened):
  ```
  <data dir>/versions/1.21.72.01/AndroidManifest.xml
  <data dir>/versions/1.21.72.01/lib/arm64-v8a/libminecraftpe.so
  assets: assets, braze-html-in-app-message-bridge.js, com_android_billingclient_heterodyne_info,
          com_android_billingclient_registration_info.binarypb, dexopt
  du -sh: 948M; <data dir>/downloads/ empty (APKs deleted after extraction)
  grep -cE 'oauth_token=|aas_et/|ya29\.' <dev log>: 0
  security find-generic-password -s games.riftal.bmac.google: exit 0
  ```
- For S-8: `versions/1.21.72.01/assets/` holds a nested `assets/` folder (from `split_install_pack`?); check the
  layout bmac-core expects before the first launch.
- UI feedback from this run became T-029/T-030 (on hold) and the whole-UI redesign.
