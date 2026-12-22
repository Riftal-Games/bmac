---
name: run-task
description: Take the next ready task through build, review, E2E and merge. Usage: /run-task or /run-task T-012
---
1. Read docs/STATUS.md. Pick the given task, or the first todo task whose depends_on are all done.
2. Run `scripts/task-start.sh <id>`; its last stdout line is the worktree path. Set status in_progress in the task file and docs/STATUS.md. Commit on main.
3. Spawn the builder for the task's area (backend-builder, ui-builder or core-builder; infra and docs tasks go to backend-builder) with the task file path and the worktree path.
4. Spawn the reviewer with the same two paths and nothing from the builder's report. A reviewer never runs on the author's model:
   - ui-builder (Sonnet 5.6): `reviewer` (Opus 5.6).
   - backend-builder, core-builder, or any task taken over by Opus 5.6: `reviewer-fable` (Fable 5.2).
   - any task built on Fable 5.2: `reviewer`.
5. On FAIL: resume the same builder with the findings (SendMessage), or start a new one in the same worktree. Then review again. If a Sonnet 5.6 agent fails review twice on the same task, give the task to an Opus 5.6 agent (the same agent type with the Agent tool's `model: opus`) in the same worktree, with the findings; its fix rounds start from zero. After 2 fix rounds on Opus 5.6, set status blocked, write why in the Log, and ask Nasir.
6. If e2e: true, spawn the e2e-tester. Read the spec it committed and its run output against the task file yourself before accepting a PASS. A FAIL goes back to the builder and counts as a round.
7. Commit any task-file changes on main first (task-finish.sh squashes the branch onto main and pushes). Run `scripts/task-finish.sh <id>`. If the full gate fails, treat it as a FAIL in step 5.
8. Set status done. Append to the Log: report summaries and the merge commit. Update docs/STATUS.md. Commit and push main.

You never edit product code yourself. If you are tempted to, the task needs a builder.
