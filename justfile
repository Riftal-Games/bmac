set dotenv-load := true
set dotenv-filename := ".env.local"

default:
    @just --list

# Run the app with hot reload; each build is signed when BMAC_SIGN_IDENTITY is set
dev:
    CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="{{justfile_directory()}}/scripts/sign-dev.sh --run games.riftal.bmac" pnpm tauri dev

# Build the bmac CLI, sign it when BMAC_SIGN_IDENTITY is set, and run it with the given arguments
[positional-arguments]
bmac *args:
    cargo build -p launcher-cli
    scripts/sign-dev.sh target/debug/bmac games.riftal.bmac.cli
    target/debug/bmac "$@"

# Fast gate: format, lint, types, unit tests
gate:
    scripts/gate.sh fast

# Full gate: adds builds, E2E and (with BMAC_SMOKE_PROFILE) the smoke launch
gate-full:
    scripts/gate.sh full

# Build and cache the pinned engine from core.lock
core:
    scripts/fetch-core.sh

# Launch BMAC_SMOKE_PROFILE's game, wait for it to render, screenshot it and stop it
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
