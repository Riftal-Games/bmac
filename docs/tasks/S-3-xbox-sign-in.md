---
id: S-3
title: Record how upstream Xbox sign-in works without the Qt UI (ADR-003)
milestone: M0
area: backend
status: in_progress
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-003-*.md
  - docs/upstream/xbox-sign-in.md
---

## Goal
Answer from upstream source and docs: how does the game get a Microsoft account sign-in under mcpelauncher, and
can bmac drive that flow with its own UI instead of the Qt one?
Time box: one sitting. Research only: no product code. No real sign-in: do not run the daemon against a live
account, open a login page, or enter credentials (Hard rule 2).

## Acceptance
- [ ] ADR-003 (Context/Options/Decision/Consequences filled) states which mechanism the client uses for the game
      versions upstream supports on macOS and for 1.26.x: msa-daemon, the XAL webview (`mcpelauncher-webview`), or both. It cites repo, file and commit.
- [ ] `docs/upstream/xbox-sign-in.md` describes the protocol between the client and the sign-in component:
      process model, IPC transport and socket or path, message types, and the point where a UI is invoked. Each fact cites a source.
- [ ] ADR-003 answers whether the flow runs without `msa-ui-qt` / `x-signin-ui-qt`, and lists what a bmac-owned UI (for example a Tauri webview) would have to implement.
- [ ] ADR-003 states where tokens are stored by default (file path pattern, format) and whether they can live only in the macOS Keychain (M4 requires that).
      It also lists the license of each sign-in component, for S-5.
- [ ] `git diff --stat main` lists only the two files above; the builder's report states no sign-in was attempted.

## Out of scope
- Any sign-in, any build of the sign-in components, any Rust or UI code (M4).
- Google Play sign-in (S-2).

## Context
- docs/PLAN.md: facts table ("Xbox sign-in (MSA) is a separate build"), M4 ("Tokens only in the macOS Keychain").
- Upstream repos (github.com/minecraft-linux): `msa-manifest`, `msa-daemon`, `msa`, `msa-daemon-client`, `msa-ui-qt`,
  `msa-ui-gtk`, `x-signin-ui-qt`, `mcpelauncher-webview` ("Xbox Authentication Library Webview"), `simple-ipc`,
  `daemon-utils`, `mcpelauncher-client`, `macos-builder` (how the macOS app wires MSA in).
- Docs: minecraft-linux.github.io (readthedocs may be dated).
- If the bedrock-mc fork changes sign-in, note it; S-1 decides the base.
- Never write account names, tokens or personal paths into the notes. Use placeholders.

## Log
