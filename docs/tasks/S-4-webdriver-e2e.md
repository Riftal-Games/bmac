---
id: S-4
title: Record the WebdriverIO embedded-provider setup (ADR-004)
milestone: M0
area: infra
status: in_progress
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-004-*.md
  - e2e/**
---

## Goal
Bootstrap already showed that WebdriverIO with the embedded provider drives the app on this Mac and in CI
(`e2e/specs/app-version.e2e.ts`). ADR-004 records that setup, its pins and its limits, so later agents do not re-learn them.
Time box: half a sitting. No product code. `e2e/**` changes only if a measurement needs one; no new specs.

## Acceptance
- [ ] ADR-004 (Context/Options/Decision/Consequences filled) lists the exact versions in use: tauri, tauri-build,
      tauri-plugin-wdio, tauri-plugin-wdio-webdriver, @wdio/* and @wdio/tauri-service, WebdriverIO, TypeScript.
      Each pin has its reason (gtk 0.18 vs 0.19 clash behind Tauri 2.12.7; tauri-service 1.5.1 on WebdriverIO 9; typescript-eslint and TS 6.0.x) and an upstream link.
- [ ] ADR-004 explains the `e2e` cargo feature: why it is a feature and not `cfg(debug_assertions)`, and how `pnpm -C e2e test` builds the app with it.
- [ ] `pnpm -C e2e test` was run in the worktree; its last 20 lines are pasted in ADR-004.
- [ ] `BMAC_SCREENSHOTS=1 pnpm -C e2e test:only` was run; `sips -g pixelWidth -g pixelHeight` of one screenshot is pasted, and the ADR
      explains the blank 32 pt strip at the bottom and why WebDriver capture is used instead of `screencapture`.
- [ ] ADR-004 records CI behaviour on `macos-26`: `gh run list --workflow ci --branch main --limit 3` output pasted, E2E step duration, and what the full gate skips (smoke launch without `BMAC_GAME_DIR`).
      Consequences name the trigger to revisit the pin (a stable 2.x of the WebdriverIO plugins).

## Out of scope
- Bumping Tauri, the plugins or WebdriverIO. New specs. Game launch E2E (M1).

## Context
- docs/PLAN.md "Setup findings (bootstrap, 17 Dec 2026)".
- src-tauri/Cargo.toml (pins and the `e2e` feature), e2e/package.json, e2e/wdio.conf.ts, e2e/specs/app-version.e2e.ts,
  .github/workflows/ci.yml, scripts/gate.sh.
- docs/tasks/T-001-version-footer.md Log: the 32 pt strip measurement (`footer.bottom == innerHeight == 688`) and the `screencapture` permission limit.

## Log
