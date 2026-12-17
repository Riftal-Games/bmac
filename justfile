set dotenv-load := true
set dotenv-filename := ".env.local"

default:
    @just --list

# Run the app with hot reload
dev:
    pnpm tauri dev

# Fast gate: format, lint, types, unit tests
gate:
    scripts/gate.sh fast

# Full gate: adds builds, E2E and (with BMAC_GAME_DIR) the smoke launch
gate-full:
    scripts/gate.sh full

# Build and cache the pinned engine from core.lock
core:
    scripts/fetch-core.sh

# Launch the game and wait for it to render (needs BMAC_GAME_DIR)
smoke:
    scripts/smoke-launch.sh

# Create the worktree and branch for a task
task-start id:
    scripts/task-start.sh {{id}}

# Rebase, full gate, squash-merge and clean up a task
task-finish id:
    scripts/task-finish.sh {{id}}

# One-time setup after cloning
setup:
    git config core.hooksPath .githooks
    pnpm install
