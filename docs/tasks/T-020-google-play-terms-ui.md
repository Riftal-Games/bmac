---
id: T-020
title: Ask the user to accept Google Play's terms with an explicit click
milestone: M3a
area: ui
status: todo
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
- [ ] `pnpm -C ui test --run` passes, with tests that: Accept calls `google_accept_terms` exactly once; Not now,
      Escape and closing the screen call it zero times; `not_required` skips the screen
- [ ] No checkbox is pre-ticked and there is no marketing e-mail option (bmac always sends `toscme=false`)
- [ ] Google's `content` is rendered as text or sanitised markup with no script, style or remote image (test with a
      fixture containing `<script>` and `<img src=https://...>`)
- [ ] Download stays disabled while terms are required (test)
- [ ] `scripts/gate.sh fast` passes

## Out of scope
- Download progress (T-021).

## Context
- FLAG: upstream's Qt UI accepts the Play terms silently (ADR-002 step 3). Nasir asked for the user to see the
  request and click Accept themselves. Do not auto-accept on any path, including retries and re-sign-in.
- Contract from T-018: `google_setup() -> { terms: "not_required" } | { terms: "required", content,
  marketing_checkbox_text }`, `google_accept_terms()`.
- `tosContent` may be HTML from Google (S-6 / ADR-006 records what it looks like).

## Log
