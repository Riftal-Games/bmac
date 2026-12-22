---
name: plan-milestone
description: Plan a milestone into task files. Usage: /plan-milestone M1
---
1. Spawn the planner with the milestone id and its definition from docs/PLAN.md.
2. Read the task files it wrote. Reject and re-run if any task breaks the sizing rules in docs/tasks/README.md.
3. Spawn `reviewer-fable` with Nasir's original request, the milestone's definition and the task file paths, and nothing from the planner's report. Tell it this is a plan review: check the files against the request and docs/tasks/README.md, with no worktree, diff or gate to run. Send findings back to the planner.
4. Update docs/STATUS.md with the task list. Commit on main.
5. Show Nasir the list and any open questions. Wait for go-ahead only if there are questions.
