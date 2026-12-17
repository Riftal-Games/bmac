# Status
Milestone: M0 (bootstrap and spikes)
Last merged: T-001 (96db640)
In progress: (none)
Next: S-1
Blocked: (none)
Waiting on Nasir: game files for S-1 (see docs/PLAN.md, M0)

## Task list
| id | title | area | status |
|---|---|---|---|
| T-001 | Show the app version in a window footer (trial task) | ui | done |

## Notes
- Bootstrap done 2026-12-17. `just gate-full` passes on main; the task loop ran end to end once (T-001).
- S-4 is mostly answered by bootstrap: WebdriverIO with the embedded provider drives the app on this Mac
  (`e2e/specs/app-version.e2e.ts`). It still needs ADR-004 to record versions and limits.
- Custom agents and skills in `.claude/` load when a Claude Code session starts. Start a new session before
  using `/run-task`, `/plan-milestone` or `/run-milestone`.
