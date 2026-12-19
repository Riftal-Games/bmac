---
id: T-081
title: Fetch the graphics set from upstream's mvk-angle.zip by hash
milestone: M3b
area: backend
status: done
depends_on: [T-080]
e2e: false
paths:
  - crates/launcher-core/src/launch_files/**
  - crates/launcher-core/src/launch/recipe.rs
  - crates/launcher-cli/tests/launch_files.rs
  - docs/upstream/client-cli.md
---

## Goal
`bmac launch-files fetch` also fills `launch-files/mvk-angle/` from minecraft-linux/angle's `mvk-angle-exp1` release,
so no developer or player copies the graphics files from an installed upstream launcher.

## Acceptance
- [ ] The sources table gains `mvk-angle.zip` (9,464,213 bytes, `0749de0e49e9322228e36bcf1b22109f9b18e4de45072929816c862a950a57e0`)
      and its four entries, named as ADR-016 records, each mapped to its recipe graphics file. Other entries in the
      zip are not extracted. Tests.
- [ ] The four files are placed as one folder: written to a temp sibling and renamed over `launch-files/mvk-angle`
      only when all four check. A failure leaves the previous folder as it was. Tests, including one wrong entry.
- [ ] One missing or wrong file among the four fetches the archive again; all four valid send no request. Tests.
- [ ] Live, run by the main session with a temp `BMAC_DATA_DIR`: `just bmac launch-files fetch` prints `ready`,
      and `shasum -a 256` of the four files matches the recipe (paste).
- [ ] `scripts/gate.sh fast` passes.

## Out of scope
- A from-source ANGLE or MoltenVK build (ADR-015 decision 3: before M6). `libmaesdk.so`, the mod. Writing
  `MoltenVK_icd.json` ourselves.

## Context
- ADR-015 decision 3: bmac fetches upstream's zip by hash at setup and never hosts Microsoft's ANGLE.
- If S-16 found that the zip's files differ from the recipe's hashes, do not start until Nasir has chosen the set
  (S-16's question); the recipe constants then change in this task, with a live world-load check by the main session.
- `launch::prepare` links the engine's `build/Frameworks/mvk-angle` to `launch-files/mvk-angle`; replacing the
  folder by rename keeps that link valid.

## Log
- 2026-12-19 Nasir: agents may download the mvk-angle and PlayFab 1.9.5 zips from GitHub for this work; mod window only up to 1.26.71.1 (2607102); remove the vendored Google-Play-API and protobuf if only validation uses them; if the zip graphics files differ, switch to them after a world-load check. Launch-files row label stays "Other files" in profileText.ts (Nasir can change it).

## Result
Merged (2026-12-19), full gate PASS. The sources table gains upstream's mvk-angle.zip (9,464,213 bytes, 0749de0e…)
with a `folder` field: all four files are written to `launch-files/.mvk-angle.fetch/`, checked against the recipe,
then swapped with `launch-files/mvk-angle` atomically (RENAME_SWAP); a failure leaves the old set as it was, a link
at either path is never followed, a leftover temp folder is cleared on every run, and a failed delete of the old set
after the swap does not fail the fetch. Live: the real zip fetched into a scratch folder gave the recipe's four
hashes; a second run printed only `ready`. Files are written 0644 (dlopen of a 0644 dylib checked by the reviewer).
Not done: a game run with the fetched set (same hashes as today's).
