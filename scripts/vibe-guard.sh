#!/usr/bin/env bash
# vibe-guard.sh — a Vibe `pre_tool` hook for sessions that work a slice.
#
# Purpose : make "a run leaves its work uncommitted, and a person decides about
#           the branch" an enforcement rather than an instruction. The hook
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
    (START + r"(?:sudo\s+)?git\s+push\b",
     "A run does not push: facty prepares the branch, and a person decides what happens to it."),
    (START + r"(?:sudo\s+)?git\s+commit\b",
     "A run leaves its work uncommitted. facty commits what you leave behind, with a message that names the slice."),
    (START + r"(?:sudo\s+)?git\s+reset\s+--hard\b",
     "A run does not rewrite history; the branch is evidence of what was attempted."),
    (START + r"(?:sudo\s+)?git\s+worktree\s+add\b",
     "You are already in the worktree for this run. Git refuses a second checkout of one branch, and a new one would move your work off the branch the run commits."),
    (START + r"(?:sudo\s+)?rm\s+-[a-zA-Z]*[rf][a-zA-Z]*\s+/(?:\s|$)",
     "Refusing to delete the filesystem."),
    # `sh -c "git push"` hides the verb behind a shell, which is the one wrapper
    # worth following: it is how a model routes around a rule it dislikes.
    (r"(?:sh|bash|zsh)\s+-c\s+[\"\x27].*(?:git\s+push|git\s+reset\s+--hard)",
     "A run does not push or rewrite history, and wrapping it in a shell does not change that."),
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
