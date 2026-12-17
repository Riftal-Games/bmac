---
id: S-5
title: Lay out license, bundling and signing options for Nasir (ADR-005)
milestone: M0
area: docs
status: done
depends_on: []
e2e: false
paths:
  - docs/decisions/ADR-005-*.md
  - docs/upstream/licenses.md
---

## Goal
Nasir can make the license, bundling and distribution decisions from one document: the obligations of every
component a shipped bmac would contain, the launcher license options, and what signing and notarization require.
Time box: one sitting. Not legal advice. The ADR stays `Status: proposed` and is flagged for Nasir; the spike does not decide.
No product code, no LICENSE file.

## Acceptance
- [x] ADR-005 has `Status: proposed`, a first line under the header that reads "Flagged for Nasir. Not legal advice.", and Context/Options/Decision/Consequences filled
      (Decision lists the options and a recommendation, not a choice).
- [x] `docs/upstream/licenses.md` has a table of every third-party part a shipped app would bundle or fetch: bmac-core and its submodules,
      ANGLE, MoltenVK, FMOD (minecraft-linux/mcpelauncher-mac-bin), `mcpelauncher-proprietary`, the sign-in components, and Rust and npm dependencies.
      Each row has license, source link and obligation (notice, source offer, redistribution limits). Rust and npm rows are summarised from `cargo metadata` and `pnpm licenses list --prod` output.
- [x] ADR-005 Options compares launcher licenses (at least a permissive one, GPL-3.0, and no license) for a launcher that runs the GPL core as a separate process, citing the FSF GPL FAQ on aggregates and separate programs.
- [x] ADR-005 lists signing and notarization needs, each with an Apple or Tauri doc link: Developer ID, hardened runtime, `notarytool`, signing of sidecar
      binaries and bundled dylibs, and the entitlements a process that maps and runs Android `.so` code likely needs (JIT, unsigned executable memory, library validation).
- [x] ADR-005 ends with a numbered list of questions for Nasir; `git diff --stat main` lists only the two files above.

## Out of scope
- Choosing the license, adding LICENSE or NOTICE files, any signing or notarization run (Human checkpoints in docs/PLAN.md).
- Game EULA interpretation beyond listing the relevant terms and links.

## Context
- CLAUDE.md Hard rules 1 and 3. docs/PLAN.md "Two repos", M6 and "Decisions for Nasir".
- The bundled set depends on ADR-001 (base, ANGLE and MoltenVK sources) and ADR-003 (sign-in components). If those
  ADRs are not merged yet, use the upstream defaults and list each item to re-check in Consequences.
- Tauri sidecars: v2.tauri.app/develop/sidecar. Tauri macOS signing: v2.tauri.app/distribute/sign/macos.
- The repo is public; no personal names, Team IDs or certificate names in the ADR.

## Log


- 2026-12-17 builder (backend-builder): ADR-005 (proposed, flagged for Nasir, not legal advice) and
  docs/upstream/licenses.md (upstream parts with pinned commits; 198 shipped Rust crates; 82 npm packages).
  Key findings: the core's own repos (client, core, common, libc-shim, webview) have no LICENSE file, only the
  manifest is GPL-3.0; FMOD (`libfmod.dylib` in mac-bin) is proprietary and non-commercial, `--disable-fmod` exists;
  the core's linker uses MAP_JIT per library, so `allow-jit` alone may not suffice; Tauri applies one
  entitlements file to every binary; upstream never signs or notarizes; no public build recipe for `mvk-angle`.
- 2026-12-17 reviewer: PASS. 20 claims checked against sources, none wrong. Four wording fixes applied (A1/A2
  arms-length contradiction, Zlib obligation, FAQ quote casing, Rust licence summary).
- 2026-12-17 merged as 76dbb90 via task-finish (rebase, full gate PASS, squash, push).
- Follow-up: ADR-005 was written before ADR-002 merged and still describes the M3 Google Play parts as waiting
  on ADR-002; re-read both together when Nasir answers the ADR-002 and ADR-005 questions.
