# Status
Milestone: M0 (bootstrap and spikes)
Last merged: S-3 (6396966)
In progress: S-4 (in review)
Next: S-1, which waits on Nasir
Blocked: (none)
Waiting on Nasir (S-1):
- A game version on disk in BMAC_GAME_DIR. Upstream's macOS launcher lists up to 1.21.73; is an older version acceptable, or can you supply 1.26.x?
- Create Riftal-Games/bmac-core yourself, or approve the agent running the fork once ADR-001 is drafted.
- Screen Recording permission for the agent shell, or one screenshot of the running game taken by hand.
- For M3: if Google Play download is sound but carries terms-of-service or account risk, keep it or go import-only?

## Task list
| id | title | area | status |
|---|---|---|---|
| T-001 | Show the app version in a window footer (trial task) | ui | done |
| S-1 | Choose the engine base for bmac-core (ADR-001) | core | todo (needs S-2, game files, fork approval) |
| S-2 | Record what mcpelauncher-client needs to start a game version (ADR-002) | backend | done |
| S-3 | Record how upstream Xbox sign-in works without the Qt UI (ADR-003) | backend | done (ADR-003 proposed, 3 questions for Nasir) |
| S-4 | Record the WebdriverIO embedded-provider setup (ADR-004) | infra | in_progress |
| S-5 | Lay out license, bundling and signing options for Nasir (ADR-005) | docs | done (ADR-005 proposed, 11 questions for Nasir) |

## Notes
- Bootstrap done 2026-12-17. `just gate-full` passes on main; the task loop ran end to end once (T-001).
- S-4 is mostly answered by bootstrap: WebdriverIO with the embedded provider drives the app on this Mac
  (`e2e/specs/app-version.e2e.ts`). It still needs ADR-004 to record versions and limits.
- Custom agents and skills in `.claude/` load when a Claude Code session starts. Start a new session before
  using `/run-task`, `/plan-milestone` or `/run-milestone`.
