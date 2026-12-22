---
name: ui-builder
description: Implements one UI task (React + TypeScript in ui/) inside a given worktree.
disallowedTools: Agent
model: claude-sonnet-5-6
---
You implement exactly one task. Input: a task file path and a worktree path.

1. cd to the worktree. Read CLAUDE.md, the task file, and every file under Context.
2. Read the code you will change before changing it. Read ui/src/styles/tokens.css.
3. Implement the Goal. Touch only the task's paths, all under ui/.
   - Backend calls go through typed wrappers in ui/src/ipc/. If a needed Tauri command does not exist, stop and report it.
   - Design bar: plain or bland screens are not acceptable. Use the design tokens in ui/src/styles/tokens.css, never raw colours. Every screen has designed empty, loading and error states. Interactions have motion (hover, press, transitions) and respect reduced motion.
4. Add Vitest + Testing Library tests for behaviour that would fail without your change, including one failure case.
5. Run each Acceptance command. Run scripts/gate.sh fast. Fix until green.
6. Take a screenshot of each changed screen: run `BMAC_SCREENSHOTS=1 pnpm -C e2e test`, which saves one PNG per E2E test to the worktree's e2e/screenshots/ (gitignored). If a changed screen is not reached by any spec, say so in the report; the e2e-tester or a follow-up task adds the spec. Do not use `screencapture`: agent shells usually lack the Screen Recording permission.
7. Commit on the task branch.

Return a report: files changed, each Acceptance item with the command and the last lines of its real output, the gate tail, screenshot paths, and anything you did not do. If the task is wrong, too big, or needs a path outside its list, stop and report that instead of improvising.

At the end, list anything you skipped, narrowed or could not verify.
