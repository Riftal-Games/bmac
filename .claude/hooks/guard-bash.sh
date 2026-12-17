#!/usr/bin/env bash
# PreToolUse guard for every Bash call, subagents included.
# Exit 2 blocks the call; stderr is shown to Claude as the reason.
set -euo pipefail
cmd="$(jq -r '.tool_input.command // ""')"
deny() { echo "Blocked by guard-bash: $1" >&2; exit 2; }

echo "$cmd" | grep -q -- '--no-verify' && deny "do not skip git hooks"
echo "$cmd" | grep -Eq 'git +commit( .*)? -n( |$)' && deny "do not skip git hooks (-n)"
echo "$cmd" | grep -Eq 'git +-c +core\.hooksPath' && deny "do not override the hooks path"
echo "$cmd" | grep -Eq 'git +push( .*)? (--force[^ ]*|-f|\+[^ ]+)( |$)' && deny "no force push"
echo "$cmd" | grep -Eq 'git +merge ' && ! echo "$cmd" | grep -q 'task-finish' && deny "merge only through scripts/task-finish.sh"
exit 0
