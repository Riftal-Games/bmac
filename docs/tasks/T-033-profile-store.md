---
id: T-033
title: Keep the launcher's profiles in a JSON file in the data folder
milestone: M3b
area: backend
status: done
depends_on: [T-031]
e2e: false
paths:
  - crates/launcher-core/src/profiles/**
  - crates/launcher-core/src/lib.rs
  - crates/launcher-cli/src/**
  - crates/launcher-cli/tests/profiles.rs
---

## Goal
launcher-core keeps the user's profiles (id, name, game version) in `<data dir>/profiles.json`, with one default
profile on first run, and the `bmac profiles` commands reach every operation.

## Acceptance
- [x] `cargo test -p launcher-core profiles::` passes, with temp-folder tests: the first `list` on an empty data
      folder writes one profile named "Default" whose version is the newest installed version (T-031) or none;
      `create` appends with a fresh id that is never reused after a delete (`next_id` kept in the file); `rename`;
      `set_version`; `delete`; deleting the last profile is refused; writes go to a temp file renamed into place.
- [x] Validation, each tested: names are trimmed, 1 to 40 characters, no control characters; a version is a plain
      version name (install's rule) or none on create; an unknown id is its own error. A file that cannot be read,
      or has a newer `schema`, is an error and is never overwritten (test: its bytes are unchanged after the call).
- [x] `bmac profiles list [--json]`, `bmac profiles create <name> [--version <v>]`, `bmac profiles rename <id> <name>`,
      `bmac profiles set-version <id> <version>` and `bmac profiles delete <id>` work against `BMAC_DATA_DIR` (CLI
      tests); output holds ids, names and versions, never a path.
- [x] `scripts/gate.sh fast`, release clippy and release tests pass (commands as in T-031).

## Out of scope
- A data folder per profile and its worlds, add-ons and packs (needs `-dd` per profile; see docs/upstream/client-cli.md,
  "The data folder"). Window size and graphics options (M2). Remembering the selected profile. Locking between the
  CLI and the app writing at once: the last write wins; say so in the module docs.

## Context
- File shape: `{"schema":1,"next_id":2,"profiles":[{"id":"p1","name":"Default","version":"1.21.72.01"}]}`, with
  `"version": null` for none; profiles keep creation order. Ids are stable so a later per-profile data folder can
  be named after them.
- The data folder may not exist on first run: create it, refusing a linked data folder as `install` does.
- ADR-008: "A profile is a name plus a game version". Duplicate names are allowed.
- No new crates; serde and serde_json are already in the workspace.
- Depends on T-031 for the installed list (default version) and because both edit lib.rs and the CLI's main.rs.

## Log
- 2026-12-18 backend-builder: `profiles` module (list/create/rename/set_version/delete, temp-file-and-rename writes,
  strict parse that leaves a bad or newer file untouched), `bmac profiles …`. Extra choices: a linked profiles.json
  is refused (`LinkedFile`); an unreadable versions folder on first list is a `Versions` error, nothing written.
- 2026-12-18 reviewer: PASS. Fix round: module doc says every new field bumps `schema` (with an upgrade step);
  clearer `LinkedFile` message; test for the `Versions` case; names refuse Unicode format characters and line or
  paragraph separators (e.g. right-to-left override), but allow ZWJ/ZWNJ (joined emoji, Persian, Devanagari).
- Open: a name made only of joiners is accepted; the format-character list is fixed at Unicode 16.
- 2026-12-18 merged as 79d0e5a via task-finish (full gate with E2E PASS).
