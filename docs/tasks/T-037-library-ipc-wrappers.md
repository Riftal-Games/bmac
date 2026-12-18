---
id: T-037
title: Add typed UI wrappers for the installed versions and the profile commands
milestone: M3b
area: ui
status: done
depends_on: [T-031, T-035]
e2e: false
paths:
  - ui/src/ipc/versions.ts
  - ui/src/ipc/versions.test.ts
  - ui/src/ipc/profiles.ts
  - ui/src/ipc/profiles.test.ts
---

## Goal
Components can call `versions_installed` and the five profile commands only through typed wrappers in ui/src/ipc/,
which pass on nothing but the contract's fields.

## Acceptance
- [x] `versionsInstalled(): Promise<string[]>` returns the names, built fresh from `name` fields; entries without a
      string name are dropped. Tests.
- [x] `profilesList`, `profilesCreate(name, version | null)`, `profilesRename(id, name)`,
      `profilesSetVersion(id, version)` and `profilesDelete(id)` use `Profile = { id: string; name: string;
      version: string | null }`, built fresh from the known fields; a malformed answer rejects with `unknown`.
      Tests check command names and argument names against the backend's.
- [x] Rejections are a `ProfileErrorKind` (`bad_profile_name`, `unknown_profile`, `last_profile`, `bad_name`,
      `disk`, `unusable`, `forbidden`) or `unknown` for anything else; the backend's own text is never passed on.
      Tests.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Hooks and components (T-038). The `planned` event (T-042).

## Context
- Follow ui/src/ipc/google.ts and versions.ts: fresh objects from known fields, kinds from a fixed list.
- Contract: T-031 (`versions_installed`) and T-035 (profiles), as merged; read src-tauri for the exact JSON.
- ESLint allows `@tauri-apps/*` imports only in ui/src/ipc/.
- Runs in parallel with T-034 (no shared paths).

## Log
- 2026-12-18 ui-builder: `versionsInstalled()` (names only), `profilesList/Create/Rename/SetVersion/Delete` with a
  `Profile` built from id/name/version; fixed `ProfileErrorKind`s, anything else `unknown` (including `internal`);
  one malformed profile rejects the whole list.
- 2026-12-18 reviewer: PASS, no required fixes. Notes: no test for `forbidden` passing through `versionsInstalled`;
  `versionsRemote` still rejects with the backend's text, not a fixed kind (follow-up).
- 2026-12-18 merged as 804ff54 via task-finish (full gate with E2E PASS).
