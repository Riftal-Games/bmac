#!/usr/bin/env bash
# The single quality gate. Local runs, agents and CI all call this script.
# Usage: scripts/gate.sh [fast|full]
set -euo pipefail
cd "$(dirname "$0")/.."
mode="${1:-fast}"

.claude/hooks/guard-bash.test.sh
cargo fmt --all -- --check
# --all-features so the e2e-only code in src-tauri is linted too.
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
pnpm -C ui lint
pnpm -C ui typecheck
pnpm -C ui test --run

if [ "$mode" = "full" ]; then
  # Release builds compile the debug-only overrides out, and the `cfg(not(debug_assertions))` tests that check
  # this exist only in a release test build. bmac-app has no such tests, and its release build is the slowest
  # by far. Should it gain release-only code, excluding it would skip that code silently, so the gate stops.
  src_tauri_release_only="$(git grep -n --untracked 'not(debug_assertions)' -- src-tauri |
    grep -v '^src-tauri/src/main.rs:[0-9]*:#!\[cfg_attr(not(debug_assertions), windows_subsystem = "windows")\]$' ||
    true)"
  if [ -n "$src_tauri_release_only" ]; then
    echo "$src_tauri_release_only" >&2
    echo "FAIL: src-tauri has release-only code; drop --exclude bmac-app from the release steps in scripts/gate.sh" >&2
    exit 1
  fi
  cargo clippy --release --workspace --exclude bmac-app --all-targets -- -D warnings
  cargo test --release --workspace --exclude bmac-app

  pnpm -C ui build
  cargo build -p launcher-cli
  pnpm -C e2e test
  if [ -n "${BMAC_GAME_DIR:-}" ]; then
    scripts/smoke-launch.sh
  else
    echo "SKIP smoke-launch: BMAC_GAME_DIR not set"
  fi
fi
echo "GATE $mode PASS"
