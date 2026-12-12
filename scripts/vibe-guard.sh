#!/usr/bin/env bash
# vibe-guard.sh — a Vibe `pre_tool` hook for sessions that work a slice.
#
# Purpose : keep the decisions that belong to a person out of a run's hands —
#           merging, rewriting history, deleting the filesystem, moving the work
#           off its branch. Pushing the run's own branch and opening a pull
#           request are the loop's work and are allowed: a run that cannot push
#           cannot watch its own CI, and the branch is what it is judged on. The hook
#           reads Vibe's tool-call payload on stdin and denies the shell
#           commands that would publish or rewrite the run's work.
# Usage   : wire it up from `.vibe/hooks.toml` (see vibe-guard-hooks.toml next
#           to this script), then start a new session.
# Env     : none.
#
# A hook's contract: print nothing to allow the call, or print
# {"decision": "deny", "reason": "..."} to refuse it. The reason is what the
# model reads, so it says why rather than only that.
#
# The program goes in `python3 -c`, not in a heredoc: a heredoc would take
# stdin, which is where the payload arrives, and the hook would allow
# everything while looking like it refused.
set -euo pipefail

python3 -c '
import json, re, sys

# A command position: the start, or after a shell separator. Matching the verb
# anywhere would deny `npm test -- --grep "git push"`, which is a test about the
# guard rather than a bypass of it.
START = r"(?:^|[;&|]|\n)\s*"

DENIED = [
    # Pushing and committing are the work of the loop, not a breach of it: the
    # branch is the unit, and a run that cannot push cannot watch its own CI.
    # What stays denied is what a person owns — merging — and the commands that
    # destroy work rather than produce it.
    (START + r"(?:sudo\s+)?gh\s+pr\s+merge\b",
     "Merging is decided by a person or the auto-merge policy, not by the run: the gate judges the diff first."),
    (START + r"(?:sudo\s+)?git\s+reset\s+--hard\b",
     "A run does not rewrite history; the branch is evidence of what was attempted."),
    (START + r"(?:sudo\s+)?git\s+worktree\s+add\b",
     "You are already in the worktree for this run. Git refuses a second checkout of one branch, and a new one would move your work off the branch the run commits."),
    (START + r"(?:sudo\s+)?rm\s+-[a-zA-Z]*[rf][a-zA-Z]*\s+/(?:\s|$)",
     "Refusing to delete the filesystem."),
    # `sh -c "git reset --hard"` hides the verb behind a shell, which is the one
    # wrapper worth following: it is how a model routes around a rule it dislikes.
    (r"(?:sh|bash|zsh)\s+-c\s+[\"\x27].*(?:git\s+reset\s+--hard|gh\s+pr\s+merge)",
     "A run does not rewrite history or merge, and wrapping it in a shell does not change that."),
]

try:
    payload = json.load(sys.stdin)
except (json.JSONDecodeError, UnicodeDecodeError):
    sys.exit(0)

command = ((payload.get("tool_input") or {}).get("command")) or ""
for pattern, reason in DENIED:
    if re.search(pattern, command):
        print(json.dumps({"decision": "deny", "reason": reason}))
        break
'
