#!/usr/bin/env bash
# Starts the game through `bmac launch` and waits for proof that it rendered.
# Becomes real in M1, when `bmac launch` exists. Until then it reports SKIP and succeeds.
set -euo pipefail
cd "$(dirname "$0")/.."

if ! cargo run -q -p launcher-cli -- launch --help >/dev/null 2>&1; then
  echo "SKIP smoke-launch: 'bmac launch' is not implemented yet (M1)"
  exit 0
fi

echo "smoke-launch: 'bmac launch' exists but this script has not been wired to it yet" >&2
exit 1
