---
id: S-7
title: Record how a Tauri webview gets Google's oauth_token cookie (ADR-007)
milestone: M3a
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-007-*.md
---

## Goal
Answer how a bmac window, built on Tauri 2.12.7 (pinned), shows Google's embedded Android sign-in page and reads the
`oauth_token` cookie when the user finishes, with no IPC exposed to the Google page.
Time box: half a sitting. Research only: no product code. No sign-in, no credentials.

## Acceptance
- [x] ADR-007 cites the Tauri 2.12.7 and wry 0.57.4 APIs used, by file:line in the cargo registry sources:
      `Webview::cookies` / `cookies_for_url` (include HTTP-only cookies), `WebviewWindowBuilder::incognito`
      (non-persistent `WKWebsiteDataStore`), `on_navigation`, `on_page_load`, `initialization_script`, `user_agent`.
- [x] ADR-007 says how bmac detects that sign-in finished (upstream: `#close` URL fragment and the cookie-added
      signal, `[sign] src/googleloginwindow.cpp:354-371`), given that WKWebView may not report fragment-only
      changes to `on_navigation`. It picks one method (for example polling `cookies_for_url` on page load and on a
      short timer) and states the limit (timeout, user closes the window).
- [x] ADR-007 says whether the page needs the `window.mm` stub upstream injects (`[sign] src/injectjs.js:15-28`)
      and how bmac provides it without a JS-to-Rust bridge, and confirms that the sign-in window is in no
      capability file, so the remote page has no Tauri IPC.
- [x] ADR-007 records the user agent bmac sends and the known risk that Google refuses embedded browsers
      ("This browser or app may not be secure"), with sources. If Nasir has approved it (see Context), it also
      records one page load with no account: whether the email field appears. Otherwise it lists this as open
      for T-023.
- [x] ADR-007 states the threading rule for reading cookies (wry blocks on a channel until the cookie store
      answers, `wry-0.57.4/src/wkwebview/mod.rs:1302-1325`): call from an async command or a background thread,
      never from the main thread.

## Out of scope
- Token exchange and storage (T-009, T-010). Any Rust in the repo. A throwaway example may be built in the
  scratchpad, outside the repo, and is not committed.
- Typing anything into the Google page.

## Context
- Nasir allows one load of Google's sign-in page in bmac's test window (2026-12-17): no account, nothing typed,
  only to see whether Google accepts the window. Record the result in ADR-007; do not repeat it.
- Found while planning (verify): `tauri-2.12.7/src/webview/mod.rs:2405-2449` (cookie API), `:1067-1079` (incognito),
  `:535` (`on_navigation`), `:695` (`on_page_load`), `:1015` (`user_agent`); `wry-0.57.4/src/wkwebview/mod.rs:278`
  (non-persistent store), `:1278-1326` (cookie reads).
- Upstream sign-in page URL: `[sign] src/googleloginwindow.cpp:24`. Upstream clears cookies before loading
  (`:326-329`). playdl-signin-ui-qt is MIT; read for behaviour, write fresh code (subject to ADR-005).
- `src-tauri/capabilities/default.json` grants only the `main` window.
- Loading Google's page with no account is still a request to Google. Do it only if Nasir has said yes to the
  question in the M3a plan; otherwise read only.
- CLAUDE.md hard rule 2: no credentials typed, stored or logged. Never log the page URL after load, cookies or tokens.

## Log


- 2026-12-17 builder (backend-builder): ADR-007. One Google page load (incognito store, `mm` stub, default WKWebView
  user agent, nothing typed or read): Google rendered its normal sign-in page with an email field and no "may not be
  secure" block. Completion by polling `cookies()` off the main thread; `cookies_for_url` panics after the window
  closes and matches domains exactly, so T-017 must not use it. Remote pages cannot invoke bmac's commands.
- 2026-12-17 Nasir: 10-minute timeout; if Google blocks the window at T-023, stop and ask (no user-agent change).
- 2026-12-17 reviewer: PASS (about 45 citations). Fixes: cancel only on window close, about:blank/srcdoc allowed,
  dot-boundary cookie domain match, measurement wording.
- 2026-12-17 merged as 0ef7fec via task-finish (rebase, full gate PASS, squash, push).
