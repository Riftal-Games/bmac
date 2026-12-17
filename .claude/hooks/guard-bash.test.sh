#!/usr/bin/env bash
# Regression cases for guard-bash.sh. Each line: A <command> (must pass) or B <command> (must block).
set -uo pipefail
hook="$(dirname "$0")/guard-bash.sh"
fails=0
while IFS= read -r line; do
  [ -z "$line" ] && continue
  want="${line%% *}"; c="${line#? }"
  if jq -n --arg c "$c" '{tool_input:{command:$c}}' | "$hook" >/dev/null 2>&1; then got=A; else got=B; fi
  if [ "$got" != "$want" ]; then echo "guard-bash: expected $want, got $got: $c" >&2; fails=$((fails + 1)); fi
done <<'CASES'
B git commit --no-verify -m x
B git commit --no-ver -m x
B git commit -m x -n
B git commit -an -m x
B git commit -nm x
B git -c core.hooksPath=/dev/null commit -m x
B git --config-env=core.hooksPath=X commit -m x
B GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.hooksPath GIT_CONFIG_VALUE_0=/tmp git commit -m x
B git push -f origin main
B git push origin main -f
B git push --force origin main
B git push --force-with-lease origin main
B git push origin +main
B git merge task/T-1
B git merge task/T-1; echo task-finish
B git -C /x merge --squash task/T-1
A git push origin main
A git push -u origin task/T-001
A git commit -m "add footer"
A git commit -am "add footer"
A git commit -m "Show the app version in a window footer (T-001)"
A scripts/task-finish.sh T-001
A just setup
B just setup; git -c core.hooksPath=/tmp commit -m x
A cargo test
A git log --oneline -5
A git commit -m "merge the footer into the frame"
A git log --no-merges
A git commit -q -m "Close S-5" && sed -n '1p' docs/STATUS.md
A git push -q origin main && grep -f patterns.txt notes.txt
B git commit -m x -n && echo done
B git push origin main -f; echo done
B git commit -m "a;b" -n
B git commit -m 'x | y' -n
B git push origin "x;y" -f
B git push origin 'main&&' --force
B git commit -anm x
B git -C /tmp/repo commit -n -m x
B bash -c "git commit -n -m x"
B eval git push -f origin main
B git commit -m "unbalanced -n
B sudo git push -f origin main
B timeout 60 git commit -n -m x
B echo x | xargs git commit -n
B bash -ec "git push -f"
B su -c "git commit -n -m x"
B ssh host "git push --force origin main"
B git commit -m a#b -n
B echo `git push -f origin main`
B echo $(git push -f origin main)
A git status # a comment
A git commit -m "-n is a sed flag"
A git commit -m "drop the merge step"
A git commit -F msg.txt
A git push origin main; sed -n '1p' f
A git status | grep -n main
CASES
[ "$fails" -eq 0 ] || exit 1
echo "guard-bash: all cases pass"
