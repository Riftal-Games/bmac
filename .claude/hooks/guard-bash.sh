#!/usr/bin/env bash
# Entry point named in .claude/settings.json. The checks live in guard_bash.py, which tokenizes the
# command the way a shell does; -I keeps Python from importing anything from the working directory.
exec python3 -I "$(dirname "$0")/guard_bash.py"
