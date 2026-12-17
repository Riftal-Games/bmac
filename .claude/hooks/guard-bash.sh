#!/usr/bin/env bash
# PreToolUse guard for every Bash call, subagents included.
# Exit 2 blocks the call; stderr is shown to Claude as the reason.
#
# This is a tripwire against honest mistakes, not a security boundary: it matches text, so a
# determined caller can get past it. The real backstops are the pre-commit hook re-run by the
# full gate in CI, and GitHub secret scanning with push protection.
set -euo pipefail
cmd="$(jq -r '.tool_input.command // ""')"
deny() { echo "Blocked by guard-bash: $1" >&2; exit 2; }
has() { printf '%s\n' "$cmd" | grep -Eqi -- "$1"; }
# "git", then any global options (-C dir, -c key=value, --long[=value]), then the subcommand.
git_='git[[:space:]]+((-C|-c)[[:space:]]+[^[:space:]]+[[:space:]]+|--[^[:space:]]+[[:space:]]+)*'

# One argument of the same command: it cannot cross ; & or |, so a later `sed -n` in a chain
# is not read as an option of an earlier git command.
arg_='[^[:space:];&|]+'

# Skipping hooks: --no-verify or any prefix of it git accepts, -n inside a short-flag cluster
# of git commit, or pointing git at another hooks directory.
has '(^|[[:space:]])--no-ver' && deny "do not skip git hooks"
has "${git_}"'commit([[:space:]]+'"${arg_}"')*[[:space:]]+-[a-z]*n[a-z]*([[:space:];&|]|$)' \
  && deny "do not skip git hooks (-n)"
has 'core\.hookspath' && deny "do not change the hooks path"
has 'GIT_CONFIG_(COUNT|KEY|VALUE|PARAMETERS)' && deny "do not inject git config through the environment"

# History rewrites on shared branches.
has "${git_}"'push([[:space:]]+'"${arg_}"')*[[:space:]]+(--force[^[:space:]]*|-[a-z]*f[a-z]*|\+[^[:space:];&|]+)([[:space:];&|]|$)' \
  && deny "no force push"

# scripts/task-finish.sh runs its own merge inside the script, which this hook never sees.
has "${git_}"'merge([[:space:]]|$)' && deny "merge only through scripts/task-finish.sh"

exit 0
