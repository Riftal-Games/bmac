# Task files

Path: `docs/tasks/T-###-short-slug.md`. Spikes use `S-#-short-slug.md`.
Only the main session changes `status` and appends to `## Log`.

## Format

```markdown
---
id: T-012
title: Launch a registered game version from the CLI
milestone: M1
area: backend            # backend | ui | core | infra | docs
status: todo             # todo | in_progress | review | done | blocked
depends_on: [T-010]
e2e: false
paths:                   # files this task may touch
  - crates/launcher-core/src/launch/**
  - crates/launcher-cli/src/**
---

## Goal
One or two sentences. What is true after this task that was not true before.

## Acceptance
- [ ] `cargo test -p launcher-core launch::` passes, including a test for a missing game dir
- [ ] `bmac launch --version <id> --dry-run` prints the exact command it would run
- [ ] With `BMAC_GAME_DIR` set, `scripts/smoke-launch.sh` sees "Loaded Minecraft library" in the log

## Out of scope
- Profiles, UI

## Context
Links to ADRs and upstream notes the builder needs.

## Log
(main session appends builder, reviewer and E2E report summaries here)
```

`title` is used as the squash-merge commit message, so write it in the imperative.

## Sizing rules

- One area per task. If it needs backend and UI, it is two tasks.
- About 400 changed lines at most.
- At most 5 acceptance checks. Each one is a command or something observable.
- If the goal needs the word "and", split it.
- Spikes are time-boxed and end in an ADR, not in product code.
