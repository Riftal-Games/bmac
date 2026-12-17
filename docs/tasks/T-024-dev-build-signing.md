---
id: T-024
title: Sign dev builds with a local identity when one is configured
milestone: M3a
area: infra
status: in_progress
depends_on: []
e2e: false
paths:
  - scripts/sign-dev.sh
  - justfile
  - e2e/package.json
  - docs/PLAN.md
---

## Goal
When `BMAC_SIGN_IDENTITY` is set, dev builds of the `bmac` CLI and the app (`just dev`, the E2E build) are
code-signed with that identity and a fixed identifier, so macOS keeps Keychain access across rebuilds.

## Acceptance
- [ ] `scripts/sign-dev.sh <binary> <identifier>` signs with `$BMAC_SIGN_IDENTITY` and prints `SKIP` (exit 0) when it
      is unset; `codesign -dv` on a signed binary shows the identifier and a non-adhoc signature (paste it, with the
      identity name and team id replaced by `<identity>`)
- [ ] Two rebuilds of the CLI give the same designated requirement (`codesign -d -r-` output identical, pasted redacted)
- [ ] The E2E build and `just dev` call the script; `pnpm -C e2e test` still passes with the variable unset
- [ ] docs/PLAN.md documents `BMAC_SIGN_IDENTITY` (set in `.env.local`) with a placeholder; no identity name, team id
      or personal path appears in any committed file (`git grep` for the team id prints nothing). No `.env.example`:
      `.gitignore` and the pre-commit hook refuse every `.env*` file on purpose.
- [ ] CI is unaffected: the variable is unset there and the full gate passes

## Out of scope
- Release signing, notarization, entitlements, hardened runtime (ADR-005 decisions).

## Context
- Nasir allows (2026-12-17) signing dev builds with his existing Apple Development identity. Its name lives only in
  his `.env.local`. The first signing may ask him to let `codesign` use the key ("Always Allow"); agents never click
  it and never type a password.
- Identifiers: `games.riftal.bmac` for the app, `games.riftal.bmac.cli` for the CLI.
- Signing runs only on this Mac; the self-hosted runner has no access to the identity, so the script must SKIP there.

## Log
