---
id: S-2
title: Record what mcpelauncher-client needs to start a game version (ADR-002)
milestone: M0
area: backend
status: in_progress
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-002-*.md
  - docs/upstream/client-cli.md
---

## Goal
Answer one question from upstream source and docs: what must a game version look like, on disk and on the
command line, for `mcpelauncher-client` to start it, and how does upstream produce that folder?
Time box: one sitting. Research only: no product code. Do not download the game or any game file.

## Acceptance
- [ ] `docs/upstream/client-cli.md` has a table of every `mcpelauncher-client` flag and environment variable
      (name, meaning, default), and names the repo and commit SHA it was read from. Each row cites a file.
- [ ] `docs/upstream/client-cli.md` describes the game folder the client expects (`-dg` or its equivalent): required
      files and directories, which ABI directory is loaded on macOS arm64, and the data folder layout. Each fact cites a source.
- [ ] ADR-002 (Context/Options/Decision/Consequences filled) describes how upstream obtains the game: version list
      source, Google Play download path, APK extraction, and where tokens for the Google account are stored. Each step cites repo, file and commit.
- [ ] ADR-002 Decision states the M3 install path: import of a file the user already has, and whether direct download
      from the user's own Google Play account is sound. Any terms-of-service or account-risk point is listed as a question for Nasir.
- [ ] `git diff --stat main` lists only the two files above; the builder's report states no Google Play request was made and no game file was fetched.

## Out of scope
- Downloading, extracting or opening any game file. Signing in to anything.
- Any Rust code (the version registry is an M1 task).
- Xbox sign-in (S-3), the core build (S-1).

## Context
- docs/PLAN.md: "Facts checked on 17 Dec 2026", M1 and M3.
- Upstream repos (github.com/minecraft-linux): `mcpelauncher-client` (flags, start-up), `mcpelauncher-ui-qt`
  (download and version management), `Google-Play-API`, `mcpelauncher-extract`, `mcpelauncher-versiondb`,
  `mcpelauncher-apkinfo`, `mcpelauncher-elfinfo`, `mcpelauncher-manifest` (submodule SHAs).
- Docs moved to minecraft-linux.github.io (the org notes that readthedocs updates broke in 2024); the readthedocs
  pages may be dated. Prefer source over docs when they differ, and say so.
- Also check the bedrock-mc fork (github.com/bedrock-mc/mcpelauncher-manifest) for any flag or layout difference, so S-1 can use these notes for either base.
- Upstream macOS data dir: `~/Library/Application Support/mcpelauncher`. Write paths relative to it; no personal paths.
- S-1 uses client-cli.md to start the game from the terminal, so the example launch command must be complete.

## Log
