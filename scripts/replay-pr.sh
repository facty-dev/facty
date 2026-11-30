#!/usr/bin/env bash
# replay-pr.sh — the fork preview: replay one real upstream PR onto a fork,
# byte-exact, so the gate can judge it before anyone points facty at live
# traffic. A preview step in the transfer protocol (ADR-0017), not a bench
# environment: a handful of PRs per repo, read the verdicts, move on.
#
# The replay is faithful by construction: the PR branch IS the upstream PR's
# head commit (pushed as-is), and the base branch is pinned at the PR's
# first commit's parent. GitHub's three-dot diff between them is exactly
# what the author submitted — no drift from the base branch having moved.
#
# Usage:
#   scripts/replay-pr.sh <owner>/<repo> <pr-number> [--gate]
#
#   <owner>/<repo>   the UPSTREAM repo the PR lives in (expressjs/express)
#   --gate           after replaying, run the review and post the comment
#
# Env: FORK_ORG (default facty-dev) — the org that holds the fork
#      GH_TOKEN, MISTRAL_API_KEY — only for --gate (MISTRAL_API_KEY for the
#      sensed checks; without it the review is the honest mechanical-only
#      abstention)
#
# The fork must exist (gh repo fork <owner>/<repo> --org "$FORK_ORG").
# The fork needs no ontology of its own: a fork serves the same project as
# its upstream, so the gate falls back to the upstream's committed ontology
# (ProjectOntology.load; an ontology committed under the fork's own slug
# always wins over that fallback).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"

REPO=""
PR=""
GATE=0
while [ $# -gt 0 ]; do
  case "$1" in
    --gate) GATE=1; shift;;
    *) if [ -z "$REPO" ]; then REPO="$1"; elif [ -z "$PR" ]; then PR="$1";
       else echo "usage: $0 <owner>/<repo> <pr-number> [--gate]" >&2; exit 1; fi
       shift;;
  esac
done
if [ -z "$REPO" ] || [ -z "$PR" ] || ! [[ "$REPO" == */* ]]; then
  echo "usage: $0 <owner>/<repo> <pr-number> [--gate]" >&2
  exit 1
fi

FORK_ORG="${FORK_ORG:-facty-dev}"
NAME="${REPO##*/}"
FORK="$FORK_ORG/$NAME"
WORK="$PROJECT_DIR/.cache/replay/$NAME"

# a work clone of the fork, with upstream as a second remote (the upstream
# always holds the historical SHAs, even if the fork were ever trimmed)
if [ ! -d "$WORK/.git" ]; then
  git clone -q --filter=blob:none "https://github.com/$FORK" "$WORK"
  git -C "$WORK" remote add upstream "https://github.com/$REPO"
fi
git -C "$WORK" fetch -q upstream

HEAD_SHA=$(gh api "repos/$REPO/pulls/$PR" --jq '.head.sha')
TITLE=$(gh api "repos/$REPO/pulls/$PR" --jq '.title')
gh api "repos/$REPO/pulls/$PR" --jq '.body' > "$WORK/body-$PR.md"
FIRST=$(gh api "repos/$REPO/pulls/$PR/commits" --jq '.[0].sha')
PARENT=$(gh api "repos/$REPO/commits/$FIRST" --jq '.parents[0].sha')

git -C "$WORK" push -q origin "$PARENT:refs/heads/replay/base-$PR"
git -C "$WORK" push -q origin "$HEAD_SHA:refs/heads/replay/pr-$PR"

URL=$(gh pr create -R "$FORK" --base "replay/base-$PR" --head "replay/pr-$PR" \
        --title "$TITLE" --body-file "$WORK/body-$PR.md")
echo "replayed $REPO#$PR -> $URL"

if [ "$GATE" = 1 ]; then
  NUMBER="${URL##*/}"
  ( cd "$PROJECT_DIR" && uv run ./facty gate-pr "$FORK" "$NUMBER" --comment )
fi
