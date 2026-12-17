#!/usr/bin/env bash
# Creates .worktrees/<id> on a new branch task/<id> from main and prints its path.
# Run from the main checkout.
set -euo pipefail
id="${1:?usage: task-start.sh <task-id>}"
root="$(git rev-parse --show-toplevel)"
wt="$root/.worktrees/$id"
git -C "$root" worktree add -b "task/$id" "$wt" main >&2
# node_modules and the local env file are not tracked, so each worktree needs its own.
pnpm -C "$wt" install --frozen-lockfile >&2
if [ -f "$root/.env.local" ]; then
  ln -s "$root/.env.local" "$wt/.env.local"
fi
echo "$wt"
