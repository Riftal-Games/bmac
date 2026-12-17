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
