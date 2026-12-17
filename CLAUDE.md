# bmac

Mac-only (arm64) launcher for Minecraft Bedrock. Tauri 2 + Rust + React.
The game runs through a separate GPL core (repo bmac-core), started as a child process.

## Start of every session
1. Read docs/STATUS.md.
2. Read the task file you were given. If you were given none and you are the main session, run the run-task skill.

## Hard rules
1. Never commit or bundle game files (APK, `.so`, assets) or account tokens. Game files stay on the user's machine, outside the repo.
2. Never type, store or log credentials. Google, Microsoft and Apple sign-ins are done by Nasir. Tests use fixtures.
3. The core is GPL-3.0 code. Keep it in its own repo and run it as its own process. Do not copy core source into this repo. The launcher's license is Nasir's decision (ADR-005). Flag license questions, do not decide them.
4. No Android emulator. No Rust rewrite of the core.
5. Never claim a check passed without pasting its real output.

## Where things go
- Logic: crates/launcher-core. Must be reachable from the `bmac` CLI (crates/launcher-cli).
- Tauri commands: src-tauri, thin wrappers only.
- UI: ui/. Talks to the backend only through typed wrappers in ui/src/ipc/ (ESLint enforces this).
- E2E specs: e2e/specs/. The app is built with the `e2e` cargo feature for them.
- Decisions: docs/decisions/ADR-###-slug.md. Upstream findings: docs/upstream/.
- Tasks: docs/tasks/T-###-slug.md (spikes: S-#-slug.md).

## Working rules
- Work only inside the worktree path you were given. Touch only the task's `paths`.
- Write the test first when fixing a bug.
- Before reporting: run `scripts/gate.sh fast` and paste the last 20 lines.
- Commit messages: imperative, with the task id. Never commit on main.
- Only the main session edits docs/tasks status and docs/STATUS.md.
- If the task is wrong or too big, stop and say so. Do not widen scope.
- No personal paths, emails or machine names in code, logs, docs or commits. The repo is public.
- Pinned versions: Tauri 2.12.7 with the WebdriverIO plugins 1.5.1, TypeScript 6.0.x. See the comments where they are pinned before bumping.

## Commands
just dev | just gate | just gate-full | just core | just smoke
just task-start T-012 | just task-finish T-012 | just setup (after a fresh clone)
