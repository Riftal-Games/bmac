---
id: T-020
title: Ask the user to accept Google Play's terms with an explicit click
milestone: M3a
area: ui
status: done
depends_on: [T-018, T-019]
e2e: false
paths:
  - ui/src/**
---

## Goal
After sign-in, when `google_setup` returns `required`, the app shows a terms screen: "Google asks you to accept the
Google Play Terms of Service before you can download", the text Google sent, and Accept and Not now buttons.
Only a click on Accept calls `google_accept_terms`.

## Acceptance
- [x] `pnpm -C ui test --run` passes, with tests that: Accept calls `google_accept_terms` exactly once; Not now,
      Escape and closing the screen call it zero times; `not_required` skips the screen
- [x] No checkbox is pre-ticked and there is no marketing e-mail option (bmac always sends `toscme=false`)
- [x] Google's `content` is rendered as text or sanitised markup with no script, style or remote image (test with a
      fixture containing `<script>` and `<img src=https://...>`)
- [x] Download stays disabled while terms are required (test)
- [x] `scripts/gate.sh fast` passes

## Out of scope
- Download progress (T-021).

## Context
- Contract as merged in T-018 (check src-tauri/src/google.rs and ipc.rs for the exact JSON):
  `google_setup() -> {state: "not_required"} | {state: "required", content, marketing_checkbox_text | null}`;
  `google_accept_terms(shown) -> "accepted" | "nothing_to_accept"`, error kind `terms_changed` when Google's terms no
  longer equal `shown` (then show the new terms by calling `google_setup` again; never accept them automatically).
  `shown` is the exact raw `content` string from `google_setup`, not the rendered text. Errors are fixed snake_case
  strings; unknown ones become `unknown`.
- Main session, 2026-12-17: never insert Google's content as HTML (no `dangerouslySetInnerHTML`). If it contains
  markup, parse it with `DOMParser` into an inert document and render only its text, keeping paragraph and line
  breaks; nothing from it executes or loads. Ignore `marketing_checkbox_text` (bmac always declines).
- FLAG: upstream's Qt UI accepts the Play terms silently (ADR-002 step 3). Nasir asked for the user to see the
  request and click Accept themselves. Do not auto-accept on any path, including retries and re-sign-in.
- `tosContent` may be HTML from Google (S-6 / ADR-006 records what it looks like).

## Log
- 2026-12-17 ui-builder: `PlayTerms` dialog, `useGoogleTerms` (`termsRequired`, `ready`), `termsText` (DOMParser into
  an inert document, text only), IPC wrappers `googleSetup` / `googleAcceptTerms(shown)`. Focus opens on the terms
  text, not Accept.
- 2026-12-17 reviewer: PASS; every auto-accept mutation caught. Main-session decisions from the review: content
  counts as HTML only if it holds a known element, else shown exactly as sent; in HTML only script and style are
  dropped; nothing visible → Accept disabled and `accept()` sends nothing ("bmac couldn't show Google's terms, so
  they can't be accepted here."). Re-review PASS.
- Known edge case, checked at T-023: HTML terms whose prose mentions a known tag literally (`press the <b> key`)
  lose that word; `<pre>` line breaks and `img` alt text are not shown. Fix if real content needs it: a "show the
  exact text Google sent" view.
- Size: about 1,300 lines (about half tests) against the 400-line rule.
- 2026-12-17 merged as 00f16c7 via task-finish (rebase, full gate with E2E PASS, squash, push).
