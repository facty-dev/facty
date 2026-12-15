#!/usr/bin/env bash
# vibe-harness.sh — a Vibe agent as the facty run loop's worker.
#
# Purpose : fill `facty run --proposer` with the real thing. The brief arrives
#           on stdin; this starts a Vibe agent in the worktree with a prompt
#           that carries the brief plus the stopping condition, and lets it
#           work until the repository's own tests pass or it runs out of turns.
# Usage   : ./scripts/vibe-harness.sh [--print-prompt] [-- extra vibe flags]
# Env     : VIBE_HARNESS_TURNS   assistant turns to allow (default 64)
#           VIBE_HARNESS_POLICY  approval policy (default auto-approve)
#
# Why auto-approve here. A headless run has nobody to answer an approval
# prompt, so under `accept-edits` every MCP call and every shell command that is
# not a file edit comes back `tool_denied` — verified 2026-12-12, the facty
# tools included. The boundary for a run is therefore not the approval prompt:
# it is the worktree (the loop works in its own checkout), scripts/vibe-guard.sh
# (denies push, commit, reset, `worktree add`, `rm -rf` through a pre_tool hook),
# the gate (which judges the diff), and `facty run`'s own rule that a change
# touching neither the ontology's source nor its tests is not ready. Auto-approve
# does skip outside_workdir, so a loop *can* write outside its worktree; the
# guard hook does not cover every path a shell can reach. Treat that as the
# accepted risk of an unattended run, not as an isolated one.
#           VIBE_HARNESS_MODEL   model alias, when you want one; an exported
#                                VIBE_ACTIVE_MODEL is honoured too, so a shell
#                                export can steer a run without editing config
#           VIBE_HARNESS_AGENT   agent profile, when you want one
#
# Two facts about `vibe -p` that shape the invocation: the model is chosen by
# the VIBE_ACTIVE_MODEL environment variable (there is no `--active-model`
# flag), and the exit status is not a report on the work — a run that finishes
# the job but uses every turn ends with `turn_limit` and a non-zero status. The
# loop reads the tests and the gate, not this exit code; the harness log keeps
# both so a person can tell which happened.
#
# Why not `/goal`: a headless run has none. Confirmed in the installed source
# rather than taken from docs — `vibe` builds its session with
# `goals=not options.headless` ("Goals start work without the user, like loops,
# so a headless run has none", app_server/_runtime.py) and `goals_available()`
# says the same in app_server/_goal.py. Sending "/goal ..." to `vibe -p` does
# not create one: the text goes to the model, which complies with it as prose.
# Verified 2026-12-12 with three probes (`/goal`, `/config`, and a goal whose
# answer looked right, which a plain instruction also produces). The durable goal here is the *outer* loop: the
# brief says what "done" is, `--max-turns` is a circuit breaker on one attempt,
# and `facty run` re-invokes the harness with the new failure output when an
# attempt falls short. Two loops, each with a named stopping condition, instead
# of one loop hoping the agent decides to continue.
#
# The turn count is not a budget. Exploring a repository, reading a spec and
# getting a test green can take many turns, and a limit that cuts that short
# buys nothing: the outer loop already bounds the run, the gate judges the diff,
# and a loop that is going nowhere changes nothing (which `facty run` detects as
# stalled). 64 exists to stop the rare runaway — a model retrying the same broken
# command until the budget burns — not to ration thinking. Measured on this repo:
# 12 was too low (the first several turns go on orienting), 16 is the floor for a
# small slice, and a real one has used more than 30.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
# The procedure travels with the harness. A worktree is a checkout of the
# *target* repository, so the project's own `.vibe/skills/` is not in it and a
# project skill would never be discovered there.
SKILL="$PROJECT_DIR/.vibe/skills/facty-slice/SKILL.md"

TURNS="${VIBE_HARNESS_TURNS:-64}"
POLICY="${VIBE_HARNESS_POLICY:-auto-approve}"
# Whichever model the operator named, most explicit first: VIBE_HARNESS_MODEL,
# then an exported VIBE_ACTIVE_MODEL, so `VIBE_ACTIVE_MODEL=opper-1214-melious
# ./facty run ...` needs neither a flag nor a config edit. The value is an
# alias, never the canonical API name: `active_model` resolves aliases only, and
# a name it cannot resolve runs Mistral Large 4 with a warning instead of failing.
MODEL="${VIBE_HARNESS_MODEL:-${VIBE_ACTIVE_MODEL:-}}"
# A run happens in the target repository, which usually has no `.vibe/config.toml`
# of its own, so the user's default model would apply. When this project names
# one, use it: a harness should not depend on whatever the operator last picked.
if [ -z "$MODEL" ] && [ -f "$PROJECT_DIR/.vibe/config.toml" ]; then
    MODEL="$(grep -m1 '^active_model' "$PROJECT_DIR/.vibe/config.toml" | cut -d'"' -f2 || true)"
fi
AGENT="${VIBE_HARNESS_AGENT:-}"
PRINT_PROMPT=""
EXTRA=()

while [ $# -gt 0 ]; do
    case "$1" in
        --print-prompt) PRINT_PROMPT=1; shift ;;
        --) shift; EXTRA=("$@"); break ;;
        -h|--help) sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "vibe-harness: unknown argument: $1" >&2; exit 2 ;;
    esac
done

BRIEF="$(cat)"

PROCEDURE=""
if [ -f "$SKILL" ]; then
    # The frontmatter is for Vibe's skill loader, not for the prompt.
    PROCEDURE="$(awk '/^---$/ { seen++; next } seen >= 2' "$SKILL")"
fi

# A heredoc inside `$( ... )` does not survive bash 3.2's parser, which macOS
# ships; attaching it to `read` keeps the text out of the command scan.
IFS= read -r -d '' PROMPT <<EOF || true
You are the worker in a facty run: an unattended attempt to make one vertical
slice of a product real, in a worktree of a repository you do not own.

## The brief

$BRIEF

## What you are here to do

Make the brief true in this worktree, and make the repository's own tests
agree. Nobody is watching this run, so do not stop to ask, and do not stop
because a first attempt failed — read the failure, change the code, run the
tests again. Keep going until the tests pass or until you are certain the
brief cannot be satisfied as written.

- Stay inside the brief's slice. Work outside it is not in scope for this run.
- Do not commit, do not push, and do not open anything. facty commits what you
  leave behind, and a person decides what happens to the branch.
- Do not create a worktree: you are in the one this run owns, and a second
  checkout of the same branch would take your work off it. Leave git worktrees,
  commits and pushes to facty and to the person reading the result.
- Stop when the tests pass *and* the change is one the gate would not refuse.
  The procedure below says how to check both. Say in one line that you stopped
  and why.

## How to work

$PROCEDURE

## Where the truth is

The brief is self-contained: the slice, the measurement, and where this
repository puts code and tests. The tree's own file may not be in this worktree,
so do not go looking for it on disk.

## Calling facty

This environment registers the \`facty\` MCP server. Use it; do not guess at what
it would answer.

- \`facty_ost_tree\` before you write anything. It prints the goal, the problems,
  the bets and the slices, so the slice id in the brief is anchored to a tree
  rather than taken on faith.
- \`facty_senses_pmat\` on the repository when you have added a lot: a parser
  counts complexity and self-admitted debt, and a rule may read that count. It is
  measurement, not judgement; the gate judges.
- \`facty_why <decision.json>\` when a verdict puzzles you: it prints the claims,
  the evidence that retired them, and the remedy.

Quote what a tool said rather than paraphrasing it. If the tools are missing,
work from the brief and say so in your report: an invented tree is worse than an
absent one.
EOF

if [ -n "$PRINT_PROMPT" ]; then
    printf '%s\n' "$PROMPT"
    exit 0
fi

command -v vibe >/dev/null 2>&1 || {
    echo "vibe-harness: no 'vibe' on PATH" >&2
    exit 127
}

# The agent can read the intent tree if the facty MCP server is configured. The
# harness does not add it — that edits the user's configuration — but it says
# how, once, so the omission is visible rather than mysterious.
USER_CONFIG="${VIBE_HOME:-$HOME/.vibe}/config.toml"
PROJECT_CONFIG="$PROJECT_DIR/.vibe/config.toml"
REGISTERED=no
for candidate in "$USER_CONFIG" "$PROJECT_CONFIG"; do
    if [ -f "$candidate" ] && grep -q 'name *= *"facty"' "$candidate" 2>/dev/null; then
        REGISTERED=yes
    fi
done
if [ "$REGISTERED" = no ]; then
    echo "vibe-harness: the facty MCP server is not configured, so the agent cannot read" >&2
    echo "  the surrounding tree. The project config registers `./facty mcp`, which" >&2
    echo "  has no built binary inside a worktree; FACTY_BIN below points it at this" >&2
    echo "  checkout's. Neither config registers it, so register the server once:" >&2
    echo "    vibe mcp add facty --transport stdio --command \"$PROJECT_DIR/target/debug/facty\" --arg mcp" >&2
fi

ARGS=(-p --trust --approval-policy "$POLICY" --max-turns "$TURNS" --output text)
# The model is an environment override, not a flag: `--active-model` does not
# exist, and a harness that guesses at flags fails before the agent starts.
[ -n "$MODEL" ] && export VIBE_ACTIVE_MODEL="$MODEL"

# Which slice this session is working, so the session_start hook can open with
# the stack above it: the outcome, the problems between it and the slice, the bet.
# `facty run` names the slice in the brief; this is the same chain, delivered
# before the model reads anything.
if [ -n "${FACTY_SLICE:-}" ]; then
    export FACTY_SLICE
fi

# The project registers `facty mcp` as a stdio server, and a worktree inherits
# that config but not the built binary. `./facty` finds this checkout's build
# through the git common dir, so the server starts there without help; FACTY_BIN
# is exported as well for the agent's own shell calls, because an MCP child does
# not inherit this script's environment (measured 2026-12-12).
if [ -z "${FACTY_BIN:-}" ]; then
    for candidate in "$PROJECT_DIR/target/release/facty" "$PROJECT_DIR/target/debug/facty"; do
        if [ -x "$candidate" ]; then
            export FACTY_BIN="$candidate"
            break
        fi
    done
fi
[ -n "$AGENT" ] && ARGS+=(--agent "$AGENT")

# `vibe -p` with no text reads the prompt from stdin, which is also how the
# brief arrives, so the two never compete for the command line.
printf '%s\n' "$PROMPT" | vibe "${ARGS[@]}" ${EXTRA[@]+"${EXTRA[@]}"}
