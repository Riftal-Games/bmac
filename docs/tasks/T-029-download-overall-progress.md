---
id: T-029
title: Show one overall download bar and the current file, with the file list behind Details
milestone: M3a
area: ui
status: done
depends_on: [T-028]
e2e: false
paths:
  - ui/src/**
  - src-tauri/src/download.rs
  - src-tauri/src/download/**
  - crates/launcher-core/src/install/**
---

## Goal
A running download shows one progress bar for the whole version ("120 MB of 770 MB"), the name of the file being
downloaded now, Cancel, and a "Details" disclosure that reveals the per-file list. Nasir asked for this at T-023
after a real download showed 12 per-file bars (base, 10 small splits, and a 677 MB `split_install_pack.apk`).

## Acceptance
- [ ] The `started` event carries the plan's total size and file count (`{"event":"started","total":n,"files":n}`),
      from launcher-core's download plan; no URL, cookie or token (extend the existing serialisation test).
- [ ] One `role="progressbar"` for the whole download with `aria-valuenow` as a percent and `aria-valuetext`
      "120 MB of 770 MB"; the current file's name shown as text; unpacking keeps its own indeterminate bar.
- [ ] "Details" is a button with `aria-expanded`, closed by default; open, it shows the per-file rows from T-021.
- [ ] Tests (mocked channel) for the overall total, current file, Details toggle, and a download whose `started` has
      no total (older backend): fall back to the sum of known file totals.
- [ ] `scripts/gate.sh fast`, `cargo test -p bmac-app`, release clippy and release tests pass.

## Context
- Contract (T-018/T-021): events `started`, `progress {file, done, total}`, `extracting`, `finished`, `failed`,
  `cancelled`; launcher-core emits one progress event per file every 500 ms plus one at completion.
- Wait for T-028 to merge (it may touch src-tauri) and for Nasir's T-023 run to finish before merging: his
  `just dev` rebuilds on every change to main.

## Log
- 2026-12-18 main session: opened at Nasir's request during T-023.
- 2026-12-18 main session: on hold. Nasir asked for a whole-UI redesign (concepts to choose from); this task is rewritten from the chosen concept.
- 2026-12-18 main session: closed without building; replaced by the concept A tasks (ADR-008).
