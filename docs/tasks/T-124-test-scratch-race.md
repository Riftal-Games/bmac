---
id: T-124
title: Stop launch tests from removing the scratch folder another test is creating in
milestone: M5
area: backend
status: done
depends_on: []
e2e: false
paths:
  - crates/**/tests.rs
  - crates/**/tests/**
  - src-tauri/src/**/tests.rs
---

## Goal
The launch tests no longer fail at random because one test cleans up the folder another is starting in.

## Acceptance
- [x] The cause is shown: a loop outside the repo, or a temporary test, gets the same `Os { code: 22, InvalidInput }`
      from `create_dir_all` while another thread removes the empty parent folder. If that is not the cause, say what is.
- [x] No test's cleanup can make another test's folder creation fail. Folders are still removed when a test ends, and
      the client's socket path stays under the 103-byte limit.
- [x] Every other test helper in `crates/` and `src-tauri/` that removes a folder shared between tests gets the same fix, or the report
      says there is none.
- [x] The launcher-core launch tests pass 50 runs in a row under load. Paste the counts.
- [x] `scripts/gate.sh fast` passes.

## Out of scope
- Product code.

## Context
- Seen once, in T-123's review, at a load average of 70 to 88:
  `a_game_that_fails_to_start_ends_begin_after_the_log_and_releases_the_claim` failed at launch/tests.rs:34,
  `fs::create_dir_all(&dir).unwrap()`, with `Os { code: 22, kind: InvalidInput }`.
- `scratch` puts each test's folder in `/tmp/bmac-launch-<pid>/`, and `Scratch::drop` calls `remove_dir` on that shared
  parent. When it is empty for a moment, that succeeds while another test is between creating the parent and its own
  folder. This is read from the code, not proved.

## Log

The same `remove_dir(parent)` is in launch/tests.rs, launch/running/tests.rs, launcher-cli/tests/launch.rs and src-tauri/src/game/tests.rs.
Builder (74f22c4; Opus 5.6): cause shown outside the repo: `create_dir_all` fails with code 22, 2 or 17 while another thread removes the shared parent, and never without that. Each test's folder now sits directly in the temp folder. Five helpers, one more than the search found (src-tauri/src/download/tests.rs). The race test failed 10 of 10 on the old helper; the launch tests passed 50 of 50 with the fix.
Review (Fable 5.2): PASS. No test weakened, no two tests can share a folder, all five helpers covered; 50 of 50 launch runs at a load of 71 to 88. Reviewed on the branch as cut; the full gate checks it on current main.
b751412 Merged. Full gate PASS.
