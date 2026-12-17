"""PreToolUse guard for every Bash call, subagents included.

Reads the hook JSON on stdin. Exit 2 blocks the call; stderr is shown to Claude as the reason.

This is a tripwire against honest mistakes, not a security boundary. The real backstops are the
pre-commit hook re-run by the full gate in CI, GitHub secret scanning with push protection, and the
self-hosted runner's own job hook.

The command is split into simple commands with a shell-aware tokenizer, so separators inside quotes
do not split a command and a later `sed -n` in a chain is not read as an option of `git commit`.
When the command cannot be tokenized, the stricter whole-text patterns decide.
"""

import json
import re
import shlex
import sys

SEPARATORS = {";", "&", "&&", "|", "||", "(", ")", "|&", ";;"}
# git commit short options that take a value: anything after them in a cluster is the value.
COMMIT_VALUE_OPTS = set("mFCct")
GIT_GLOBAL_VALUE_OPTS = {"-C", "-c", "--git-dir", "--work-tree", "--namespace", "--exec-path"}


class Blocked(Exception):
    pass


def deny(reason):
    raise Blocked(reason)


def check_text(cmd):
    """Checks that hold anywhere in the text, quoted or not."""
    if re.search(r"(^|\s)--no-ver", cmd):
        deny("do not skip git hooks")
    if re.search(r"core\.hookspath", cmd, re.I):
        deny("do not change the hooks path")
    if re.search(r"GIT_CONFIG_(COUNT|KEY|VALUE|PARAMETERS)", cmd, re.I):
        deny("do not inject git config through the environment")


def check_text_strict(cmd):
    """Fallback for commands the tokenizer rejects: any git commit/push/merge in the text counts."""
    if re.search(r"git\s.*commit(\s+\S+)*\s+-[a-z]*n[a-z]*(\s|$)", cmd, re.I):
        deny("do not skip git hooks (-n)")
    if re.search(r"git\s.*push(\s+\S+)*\s+(--force\S*|-[a-z]*f[a-z]*|\+\S+)(\s|$)", cmd, re.I):
        deny("no force push")
    if re.search(r"git\s.*\bmerge(\s|$)", cmd):
        deny("merge only through scripts/task-finish.sh")


def simple_commands(cmd):
    # Newlines and backticks end commands too; inside quotes the replacement stays literal text.
    text = cmd.replace("\n", " ; ").replace("`", " ; ")
    lexer = shlex.shlex(text, posix=True, punctuation_chars=";&|()")
    lexer.whitespace_split = True
    # Bash starts a comment only at the start of a word, shlex anywhere in one. With no comment
    # handling, a comment is checked like code: stricter, never looser.
    lexer.commenters = ""
    current = []
    for token in lexer:
        if token in SEPARATORS:
            if current:
                yield current
            current = []
        else:
            current.append(token)
    if current:
        yield current


def check_commit(args):
    i = 0
    while i < len(args):
        tok = args[i]
        if tok == "--":
            return
        if tok.startswith("--"):
            if tok.startswith("--no-ver"):
                deny("do not skip git hooks")
        elif tok.startswith("-") and len(tok) > 1:
            for pos, ch in enumerate(tok[1:], start=1):
                if ch == "n":
                    deny("do not skip git hooks (-n)")
                if ch in COMMIT_VALUE_OPTS:
                    if pos == len(tok) - 1:
                        i += 1
                    break
        i += 1


def check_push(args):
    for tok in args:
        if tok == "--":
            break
        if tok.startswith("--force"):
            deny("no force push")
        if re.match(r"^-[A-Za-z]*f[A-Za-z]*$", tok):
            deny("no force push")
        if tok.startswith("+"):
            deny("no force push")


def check_git(args):
    i = 0
    while i < len(args) and args[i].startswith("-"):
        opt = args[i]
        i += 2 if opt in GIT_GLOBAL_VALUE_OPTS else 1
    if i >= len(args):
        return
    sub, rest = args[i], args[i + 1 :]
    if sub == "commit":
        check_commit(rest)
    elif sub == "push":
        check_push(rest)
    elif sub == "merge":
        deny("merge only through scripts/task-finish.sh")


def check(cmd, depth=0):
    check_text(cmd)
    if depth > 3:
        return
    try:
        commands = list(simple_commands(cmd))
    except ValueError:
        check_text_strict(cmd)
        return
    for argv in commands:
        # git may follow any runner (sudo, timeout, xargs, env, ...), so every `git` word starts a
        # git command, not only the first word.
        for index, tok in enumerate(argv):
            if tok.rsplit("/", 1)[-1] == "git":
                check_git(argv[index + 1 :])
        # A multi-word argument may be a script for another shell (bash -ec, su -c, ssh, eval).
        for tok in argv:
            if any(ch.isspace() for ch in tok):
                check(tok, depth + 1)
        if argv and argv[0] == "eval":
            check(" ".join(argv[1:]), depth + 1)


def main():
    try:
        payload = json.load(sys.stdin)
    except ValueError:
        return 0
    cmd = (payload.get("tool_input") or {}).get("command") or ""
    try:
        check(cmd)
    except Blocked as blocked:
        print(f"Blocked by guard-bash: {blocked}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
