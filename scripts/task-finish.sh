#!/usr/bin/env bash
# Rebases a task branch on main, runs the full gate in its worktree, squash-merges it,
# pushes main and removes the worktree. Run from the main checkout, on main.
set -euo pipefail
id="${1:?usage: task-finish.sh <task-id>}"
root="$(git rev-parse --show-toplevel)"
wt="$root/.worktrees/$id"

[ "$(git -C "$root" branch --show-current)" = "main" ] || { echo "main checkout is not on main" >&2; exit 1; }
[ -z "$(git -C "$wt" status --porcelain)" ] || { echo "uncommitted changes in $wt" >&2; exit 1; }
( cd "$wt" && git rebase main && scripts/gate.sh full )

title="$(sed -n 's/^title: //p' "$root"/docs/tasks/"$id"-*.md | head -1)"
[ -n "$title" ] || { echo "no task file with a title for $id in docs/tasks" >&2; exit 1; }

git -C "$root" merge --squash "task/$id"
git -C "$root" commit -m "$title ($id)"
git -C "$root" worktree remove "$wt"
git -C "$root" branch -D "task/$id"
git -C "$root" push origin main
