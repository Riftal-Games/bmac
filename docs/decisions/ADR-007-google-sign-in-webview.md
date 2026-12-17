# ADR-007: How a bmac window shows Google's sign-in page and reads the `oauth_token` cookie

Status: proposed
Date: 2026-12-17
Spike: S-7

Source keys: `[sign]` is github.com/minecraft-linux/playdl-signin-ui-qt at `e51b73fa93497d8499cc8b77307335da6c5df5a4`
(pinned by `[uim]`, see ADR-002). Rust sources are cited by path inside the cargo registry, at the versions in bmac's
`Cargo.lock`: `tauri-2.12.7`, `tauri-runtime-wry-2.12.5`, `wry-0.57.4`, `cookie-0.18.4`, `url-2.5.9`. Measurements
come from a throwaway Tauri app built outside the repo against the same lock file (not committed). Licence facts here
are subject to ADR-005; this ADR draws no licence conclusion.

## Context

ADR-006 starts the Google Play client from the `oauth_token` that Google's embedded Android sign-in page leaves as a
cookie. Upstream shows that page in Qt WebEngine. T-017 must do the same in a Tauri window, and needs to know before
any code:

- which Tauri and wry calls give it a throwaway cookie store, the page events and the cookie, HTTP-only included;
- how it knows the user has finished;
- whether the page needs upstream's injected `window.mm` object, and how to give it one without a JS-to-Rust bridge;
- that the Google page cannot call bmac's commands;
- whether Google accepts a WKWebView at all;
- on which thread cookies may be read.

### What upstream does

- Loads `https://accounts.google.com/embedded/setup/v2/android?source=com.android.settings&xoauth_display_name=Android%20Phone&canFrp=1&canSk=1&lang=en&langCountry=en_us&hl=en-US&cc=us`.
  [sign] `src/googleloginwindow.cpp:24,303`
- Sets no user agent (no `setHttpUserAgent` anywhere in `[sign]`), so Google sees Qt WebEngine's default, which
  names `QtWebEngine` and `Chrome`.
- Uses the profile of the `QWebEngineView` and deletes all its cookies before loading. [sign] `src/googleloginwindow.cpp:326-329`
- Injects, at document creation in the main world, `qwebchannel.js` plus `injectjs.js`, which defines `window.mm` with
  `showView()`, `setAccountIdentifier(id)` and `log(what)`. The first two call back into C++ over a `QWebChannel`.
  [sign] `src/googleloginwindow.cpp:319-324,332-352`, `src/injectjs.js:15-28`, `include/googleloginwindow.h:58-71`
- Keeps a spinner on screen and shows the web view only when the page calls `mm.showView()`; stores the e-mail the
  page passes to `mm.setAccountIdentifier`. [sign] `src/googleloginwindow.cpp:159-169,374-376`, `include/googleloginwindow.h:55,68-69`
- Takes `oauth_token` (and `user_id`) from the cookie store's `cookieAdded` signal, and moves to its own "encrypt"
  page when the URL fragment becomes `close`. [sign] `src/googleloginwindow.cpp:354-358,366-371`
- Treats a failed load as "check your connection" and offers manual entry of the cookie value. [sign] `src/googleloginwindow.cpp:171-204,360-364`

## Findings

### 1. The APIs, at the pinned versions

| Need | Tauri 2.12.7 | Underneath |
|---|---|---|
| Separate window on a remote URL | `WebviewWindowBuilder::new(&app, label, WebviewUrl::External(url))`, `.build()` (`src/webview/webview_window.rs:101,489`) | |
| Throwaway cookie store | `WebviewWindowBuilder::incognito(true)` (`src/webview/webview_window.rs:1119`; documented for macOS as "Uses the nonPersistent DataStore" at `src/webview/mod.rs:1067-1079`) | passed through as `with_incognito` (`tauri-runtime-wry-2.12.5/src/lib.rs:4745`); wry picks `WKWebsiteDataStore::nonPersistentDataStore` whenever `incognito` is set, before any data-store identifier (`wry-0.57.4/src/wkwebview/mod.rs:270-290`, line 278) |
| Allow or cancel a navigation | `on_navigation(Fn(&Url) -> bool)` (`src/webview/webview_window.rs:266`, `src/webview/mod.rs:535`); Tauri calls bmac's handler first, then plugin hooks (`src/manager/webview.rs:601-628`) | wry's `decidePolicyForNavigationAction` (`wry-0.57.4/src/wkwebview/navigation.rs:64-102`); it runs for sub-frames too |
| Page events | `on_page_load(Fn(WebviewWindow, PageLoadPayload))` (`src/webview/webview_window.rs:421`, `src/webview/mod.rs:695`) | `Started` on `didCommitNavigation`, `Finished` on `didFinishNavigation` (`wry-0.57.4/src/wkwebview/navigation.rs:17-61`). wry implements no `didFail…Navigation` method (`wry-0.57.4/src/wkwebview/class/wry_navigation_delegate.rs:49-104`), so a page that fails to load never sends `Finished` |
| Script before the page's own scripts | `initialization_script` (main frame only) (`src/webview/webview_window.rs:1008`, `src/webview/mod.rs:943`) | |
| User agent | `user_agent(&str)` (`src/webview/webview_window.rs:1062`, `src/webview/mod.rs:1015`) | `setCustomUserAgent` (`tauri-runtime-wry-2.12.5/src/lib.rs:4980-4981`, `wry-0.57.4/src/wkwebview/mod.rs:941-946`) |
| Refuse `window.open` | `on_new_window(...)` returning `NewWindowResponse::Deny` (`src/webview/webview_window.rs:315`, `src/webview/mod.rs:258`) | |
| No web inspector | `devtools(false)` (`src/webview/webview_window.rs:1232`) | |
| Cookies, HTTP-only included | `WebviewWindow::cookies()` and `cookies_for_url(url)` (`src/webview/webview_window.rs:2710,2735`; `src/webview/mod.rs:2405-2449`: "including HTTP-only and secure cookies") | `WKHTTPCookieStore getAllCookies` (`wry-0.57.4/src/wkwebview/mod.rs:1302-1326`); `cookies_for_url` filters that list (`:1278-1300`) |

Measured in the throwaway app against a local page that set `oauth_token=...; HttpOnly` (a fixture value):
`cookies()` returned it with `http_only=Some(true)`, about 2.7 ms per call. With `incognito(true)` nothing is shared
with the main window's store and nothing reaches disk, so bmac does not need upstream's delete-all step.

Two differences between the two cookie calls matter for T-017:

- `cookies_for_url` keeps only cookies whose domain is exactly the URL's domain (`wry-0.57.4/src/wkwebview/mod.rs:1285`,
  `cookie.domain() == url.domain()`; the `cookie` crate strips one leading dot, `cookie-0.18.4/src/lib.rs:807-815`). A
  cookie set for `.google.com` is not returned for `https://accounts.google.com/`, and `Url::domain()` is `None` for an
  IP address, so nothing is returned for `http://127.0.0.1/`.
- `cookies_for_url` panics in the calling thread when the window has already closed: Tauri sends the request to the
  event loop, which drops it when the webview is gone (`tauri-runtime-wry-2.12.5/src/lib.rs:3645-3651`, no `else`),
  and then calls `rx.recv().unwrap()` (`:1694`). Measured: `panicked at .../tauri-runtime-wry-2.12.5/src/lib.rs:1694:15:
  called Result::unwrap() on an Err value: RecvError`. `cookies()` goes through the `getter!` macro, which maps the
  same case to an error (`:196-203,1697-1699`); measured: `cookies() is_err=true` after close.

### 2. Knowing that sign-in finished

Upstream has two signals: the `#close` fragment, and `cookieAdded` for `oauth_token` (section "What upstream does").
Tauri has no cookie-added event; WKWebView's `WKHTTPCookieStoreObserver` is not exposed by Tauri or wry.

What WKWebView reports for a fragment change, measured on a local page:

| Page action | `on_navigation` | `on_page_load` | `webview.url()` afterwards |
|---|---|---|---|
| `location.hash = "close"` | called with `...#close` | not called | ends in `#close` |
| `history.pushState({}, "", "#pushed")` | not called | not called | not checked |

So `on_navigation` sees a fragment change only when the page assigns `location`, and which way Google's page does it
is unknown. `on_page_load` never sees one.

### 3. `window.mm`, and no IPC for the Google page

**The stub.** Google's page calls `mm.showView()` and `mm.setAccountIdentifier(...)` (it is the interface Android's
setup wizard provides; upstream waits for `showView` before it shows anything). Whether the page breaks without the
object was not tested: the one allowed load used the stub. bmac shows its window at once and gets the e-mail from the
token exchange (ADR-006, R1 `Email`), so it needs neither value. A plain-JS object with three empty functions,
injected with `initialization_script`, matches what the page expects and sends nothing anywhere. It reads no form
field and keeps no argument.

**IPC reachability.** Tauri adds its IPC scripts to every webview it creates, remote pages included
(`tauri-2.12.7/src/manager/webview.rs:159-226`), and registers the IPC handler for each (`:555`). bmac sets
`withGlobalTauri: true` (`src-tauri/tauri.conf.json`), so the global API script is added too (`:218-221`). Measured:
`typeof window.__TAURI_INTERNALS__` is `"object"` on Google's page and on a local remote page. What stops the page is
the access check:

- A page is local only if its URL is on the `tauri://` origin, on the same scheme, host and port as `devUrl` (dev) or
  `frontendDist` (release), or on a custom protocol bmac registered (`tauri-2.12.7/src/webview/mod.rs:1961-2002`,
  `src/manager/mod.rs:345-359`, `url-2.5.9/src/lib.rs:520-523`). Google's page is remote.
- For a remote origin, every command, app commands included, must be allowed by a capability that names the window
  and has a matching `remote` URL; otherwise it is rejected (`tauri-2.12.7/src/webview/mod.rs:2076-2109`,
  `src/ipc/authority.rs:58-64,462-480`). Measured: a remote page's `invoke("probe")` for an app command was rejected.
- The one command exempt from the check, `plugin:__TAURI_CHANNEL__|fetch`, only returns channel data queued for the
  calling webview (`tauri-2.12.7/src/ipc/channel.rs:92-100,485-505`). bmac sends no channel to the sign-in window.

`src-tauri/capabilities/default.json` and `src-tauri/capabilities-e2e/wdio.json` both list only `"windows": ["main"]`,
and neither has a `remote` section.

### 4. User agent, and the one page load

**Known risk.** Google blocks sign-in from embedded browsers in some flows:

- "Upcoming security changes to Google's OAuth 2.0 authorization endpoint in embedded webviews", Google Developers
  Blog, 2021-06-29: OAuth requests from embedded webviews blocked from 2021-09-30, error `disallowed_useragent`. This
  is about the OAuth authorization endpoint, not the Android setup page upstream uses.
- Google Account Help, "Sign in with a supported browser" (support.google.com/accounts/answer/7675428): Google may
  block sign-in from browsers that lack JavaScript, are controlled by automation, or are "embedded in a different
  application". This is Google's help page on the browsers it blocks. It does not contain the words "This browser
  or app may not be secure", and this spike never saw that error page, so which page the error links to is not
  verified here.

Neither says how Google detects an embedded browser. WKWebView's default user agent, measured on this Mac
(macOS 27, arm64): `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)`. It
lacks Safari's `Version/… Safari/…` tokens, which is the usual sign of an embedded WKWebView.

**The page load** (approved by Nasir 2026-12-17, done once, not repeated). Throwaway Tauri 2.12.7 app, wry 0.57.4,
`incognito(true)`, `devtools(false)`, the `window.mm` stub, **no** `user_agent` call, upstream's URL
([sign] `:24`), no capability for the window. Nothing was typed or clicked, no cookie was read. The probe looked at
the page 6 s after `Finished`, and the window closed itself about 9 s after `Finished`.

| What | Result |
|---|---|
| User agent sent | WKWebView's default (above), read back from `navigator.userAgent` |
| Navigations | five `on_navigation` calls: three with host `accounts.google.com`, then two with no host (probably `about:blank` frames). `on_navigation` cannot tell a top-level navigation from a sub-frame one |
| Page events | `Started`, then `Finished`, about 1.1 s apart |
| Rendered | Google's "Sign in" page: "Use your Google Account. The account will be added to this device and available to other Google apps.", an **"Email or phone" field**, "Forgot email?", "Create account", "Next". Title `Sign in - Google Accounts` |
| Block page | none: no "may not be secure", "couldn't sign you in" or "unsupported browser" text |
| Credentials, consent or CAPTCHA asked | only the e-mail field shown, nothing entered |
| HTTP status | not observable: Tauri exposes no response status, and WebKit's `PerformanceNavigationTiming` has no `responseStatus` |
| Screenshot | taken with `WKWebView takeSnapshotWithConfiguration`; kept outside the repo, not committed |

So Google serves the email step of the embedded Android page to an unmodified WKWebView. Whether it accepts the
password, two-step and "I agree" steps, and sets `oauth_token`, is only known after a real sign-in (T-023).

### 5. Threading

`cookies()` and `cookies_for_url()` send a message to the event loop and block on a channel for the answer
(`tauri-runtime-wry-2.12.5/src/lib.rs:196-203,1686-1699`). The event loop calls wry, which asks
`WKHTTPCookieStore.getAllCookies` and waits on another channel, spinning the main run loop in 2 ms steps for at
least 1 s before it gives up (the 1 s counts only the 2 ms receive timeouts, not the time spent in the run loop) with "timed out waiting for cookies response" (`wry-0.57.4/src/wkwebview/mod.rs:1302-1326`,
`:1558-1584`; the comment there says 3 s, the code says `let limit = 1.;`).

Called on the main thread, Tauri skips the queue and runs the request inline (`tauri-runtime-wry-2.12.5/src/lib.rs:259-276`),
so wry spins a nested run loop inside whatever callback is running. Measured: from inside `on_page_load` it returned
in 2.7 ms and did not deadlock on macOS, but it can freeze the UI for up to a second, and Tauri documents a deadlock on
Windows for the same call (`tauri-2.12.7/src/webview/mod.rs:2439-2440`). `on_page_load` and `on_navigation` run on
the main thread (`wry-0.57.4/src/wkwebview/class/wry_navigation_delegate.rs:43`, `thread_kind = MainThreadOnly`).

## Decision

1. **Window.** T-017 opens a `WebviewWindow` with label `google-sign-in` on upstream's URL ([sign] `:24`), with
   `incognito(true)`, `devtools(false)`, `initialization_script(<mm stub>)`, `on_new_window(|_, _| Deny)`, and an
   `on_navigation` that allows `https` URLs, `about:blank` and `about:srcdoc` (sub-frames reach this handler too),
   plus the debug-only override origin from T-017/T-022, and logs nothing. A fresh non-persistent store per window
   replaces upstream's delete-all step.
   - Open risk for T-023: this filter was never run against Google's page. The one load allowed every navigation and
     saw two host-less ones. If Google's flow uses another scheme (for example `data:`, `blob:` or `intent:`), the
     filter cancels it and the page may stall; T-023 records whether any navigation was refused.

2. **User agent: WKWebView's default; T-017 does not call `user_agent`.** It is the one that was measured to get the
   email step, and it does not claim to be another browser. Nasir decided (2026-12-17): if Google blocks the window
   in T-023, stop and ask him. A Safari or other user agent is not pre-approved.

3. **`window.mm`: a no-op JS stub**, defined with `initialization_script`:
   `window.mm = { showView: noop, setAccountIdentifier: noop, log: noop }`. No callback to Rust, no stored argument,
   no `QWebChannel` equivalent. bmac shows the window at once instead of waiting for `showView`.

4. **No IPC for the Google page.** The `google-sign-in` label goes in no capability file, and no capability gets a
   `remote` section. Any fake sign-in page (T-022) is served from a port other than `devUrl`'s (1420), because a page
   on the `devUrl` origin counts as local and may call bmac's commands.

5. **Completion: poll the cookie store.** One background task (`tauri::async_runtime::spawn_blocking`, or an async
   command awaiting one) calls `WebviewWindow::cookies()` once a second, and once more as soon as `on_page_load`
   reports `Finished` (the handler only wakes the task; it reads nothing itself). The first `oauth_token` cookie whose
   domain matches is the result. A cookie domain matches when, after removing one leading dot, it is:
   - equal to the sign-in URL's host string (`accounts.google.com`; for the debug override, its host, `localhost` or
     an IP address), or
   - `google.com`, and only when the sign-in host ends with `.google.com` (a suffix match on a dot boundary).

   No other parent domain is accepted: not `le.com`, not `com`, never a public suffix. Comparison is ASCII
   case-insensitive. T-017 tests each case.

   The task then closes the window and hands the value to T-010. The `#close` fragment is not used: `on_navigation`
   misses it if the page uses `pushState`, and the cookie is what bmac needs anyway.
   - `cookies()`, not `cookies_for_url()`: the latter panics once the window is closed and drops parent-domain
     cookies (Findings 1). The domain match is a launcher-core function on the cookie list, testable without a webview.
   - `user_id` is not read: ADR-006's exchange needs only the token.
   - Cancelled: only on `WindowEvent::Destroyed` for the sign-in window, or when `get_webview_window("google-sign-in")`
     returns `None` before a poll. A `cookies()` error alone is not a cancel: a slow cookie store also returns an error
     (wry's timeout becomes `FailedToSendMessage`, `tauri-runtime-wry-2.12.5/src/lib.rs:3815`), so the task retries
     on the next poll.
   - Timed out: 10 minutes without the cookie gives `timed_out` and closes the window. Ten minutes covers typing,
     two-step codes and the terms page; it is a launcher-core constant. Confirmed by Nasir 2026-12-17.
   - No `Finished` ever arrives when the page fails to load (wry reports no failures), so the timeout is also the
     network-error path. T-017 may show its own "still loading" hint; that is UI, not completion.

6. **Threading rule.** `cookies()` is called only from an async command or a background thread, never from the main
   thread: not in `on_page_load`, `on_navigation`, window-event handlers or a sync command. The calling thread must
   not hold anything the main thread waits on, since the call blocks until the main thread answers.

7. **What is never logged**: the page URL after load (host at most, and only in a debug build), cookie names or
   values, the token, the e-mail. The cookie list is dropped as soon as the token is taken.

## Consequences

For the tasks that follow (the main session decides on the task-file changes; this spike makes none):

- **T-017**: Decisions 1 to 7. Its Context says to use `cookies_for_url`; ADR-007 replaces that with `cookies()` and a
  launcher-core host match (which also fixes the IP-address case the Context mentions). Its acceptance items stand:
  the cookie-picking test covers "other host", "`google.com` parent", "`le.com` and `com` rejected", "no cookie" and
  "IP host"; `cancelled` maps from window close (not from a `cookies()` error) and `timed_out` from the 10-minute
  limit.
- **T-022**: the fake page sets `oauth_token` with `HttpOnly`, is served from a localhost port other than 1420, and
  can test both a `location.hash` and a `pushState` ending, which the cookie poll must handle the same way.
- **T-023**: answers what this spike could not: whether Google lets an unmodified WKWebView through password, two-step
  and terms, sets `oauth_token`, and on which domain; and whether the `on_navigation` filter refused any navigation.
  If Google blocks the window, stop and ask Nasir (Decision 2).
- `withGlobalTauri: true` puts `window.__TAURI__` into the Google page as well. It grants nothing (Findings 3), but the
  main session may want to check whether the UI still needs it.

Easy: no JS bridge, no new crate, no capability change; the throwaway store needs no cleanup.

Hard: completion is a poll, not an event; a failed load is only noticed by the timeout.

## Licence notes (subject to ADR-005, not decided here)

- `[sign]` is MIT (`LICENSE`, "Copyright (c) 2018 MrARM"). Read for behaviour only. bmac would reuse the sign-in URL
  and the three function names Google's page calls on `window.mm`; no code is copied.
- Tauri, tauri-runtime-wry and wry are Apache-2.0 OR MIT, already in bmac's tree.

## Questions for Nasir

1. **Timeout.** Answered 2026-12-17: 10 minutes (Decision 5).
2. **User agent if blocked.** Answered 2026-12-17: if Google blocks the window in T-023, stop and ask Nasir; no other
   user agent is pre-approved (Decision 2).
