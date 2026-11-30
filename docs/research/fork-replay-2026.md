# The fork preview: replay a repo's real PRs before live gating

**What this is:** a preview step in the any-repo transfer protocol
([ADR-0017](../adr/0017-gate-factory-transfer-protocol.md)) — after
`research` induces the ontology and before `calibrate`/`gate` face live
traffic, replay a handful of the repo's *real* PRs on a fork under our
own org and read the verdicts: a few PRs per repo, public links, zero
noise for the upstream maintainers. The bench stays the benchmark —
[facty-bench](https://github.com/facty-dev/facty-bench) and its mutant
corpus remain the regression layer; this adds the realism pass the
fixtures cannot provide.

## The method (why the replay is byte-exact)

```
upstream PR                      fork
-----------                      ----
first commit's parent  ─────►  replay/base-<n>   (pinned base branch)
head SHA               ─────►  replay/pr-<n>    (the PR's own commits)
```

The PR branch is the upstream PR's head commit pushed as-is; the base
branch is pinned at the PR's first commit's parent. GitHub's three-dot
diff between them is exactly what the author submitted.

Two failure modes this avoids, both hit during the pilot:

1. **Replaying against `master` drifts the diff.** The historical base
   SHA is often no longer an ancestor of today's `master`, so the
   merge-base falls back years and the "replay" carries unrelated
   history. The pinned base branch is required, not a nicety.
2. **Applying diffs by hand needs fuzz.** Pushing the real commits
   removes the apply step entirely — the replay IS the PR.

A fork needs no ontology of its own: a fork serves the same project as
its upstream, so `ProjectOntology.load` falls back to the upstream's
committed ontology (an ontology committed under the fork's own slug
always wins).

## The pilot: express, 10 real PRs (2026-11-30)

Sampled from the upstream's own history: 3 merged PRs (presumptively
good) and 7 closed-unmerged PRs (the maintainer's actual rejections,
reasons read from the closing comments). Gated blind — the review reads
only title, description, and diff.

| Upstream | Maintainer said | Review verdict | Read |
|---|---|---|---|
| #7529 (merged) | — | ready | agree |
| #7580 (merged) | — | ready — config-only | agree |
| #4803 (merged) | — | ready | agree |
| #7604 | "Duplicate of #7467" | ready | integrity-clean; duplicates are a repo-state property |
| #7589 | "Duplicate of #7533" | ready | same |
| #7601 | "Duplicate of #7539" | ready — config-only | the slop wave; noise is not an integrity defect |
| #7571 | "Please don't open PRs for this" | ready | policy, not a changeset property |
| #7428 | "Closing due to inactivity" | ready | staleness, not a changeset property |
| #7599 | "Test your tools in your own repos" | **blocked** | the "test suite" PR smuggled source changes — a `PROD_API_KEY` live-format export in `lib/utils.js` the description never mentions |
| #7585 | "Your PRs include commits from your earlier PRs" | **blocked** | `lib/request.js` + `lib/response.js` behavior changes, zero tests — the same finding the maintainer made by eye |

All replays and verdict comments are public on
[facty-dev/express](https://github.com/facty-dev/express/pulls).

## What the pilot teaches

1. **Zero false positives on merged PRs** (3/3 ready).
2. **Real rejections of agent PRs decompose into process vs integrity.**
   Five of seven were process rejections — duplicates, unwanted scope,
   staleness — which are invisible in the changeset and rightly outside
   the changeset gate's remit. The review passing them on integrity
   grounds is correct, not a miss: a duplicate of a good fix is still a
   well-formed changeset.
3. **The review caught both integrity rejections**, and both are things
   a person cares about: one hid a secret-shaped export under a
   test-only framing; the other was the exact stacked-commits problem
   the maintainer complained about, found mechanically from the diff
   alone.
4. **The process slice is mechanically checkable too — against the PR
   graph, not the diff.** Duplicate detection ("does an open PR with
   substantially the same diff already exist?") is a query, and it is
   the slop-PR filter maintainers actually want. That check belongs in a
   future repo-state layer, deliberately outside the changeset gate.

## Caveats

- n=10, one repository, one session — a pilot study, not a benchmark.
- Maintainer labels carry social noise in both directions: merged does
  not mean good, rejected does not mean bad. The pilot reads the
  *stated* rejection reasons and classifies agreement, not blind
  scoring.
- The review's sensing ran live for the pilot (not replayed from cache);
  the verdicts are deterministic given the same inputs.

## How to run it

```bash
gh repo fork expressjs/express --org facty-dev --clone=false   # once
scripts/replay-pr.sh expressjs/express 4803 --gate
```

`FORK_ORG` selects the org (default `facty-dev`); `--gate` runs the
review and posts the verdict comment on the replayed PR. Without
`MISTRAL_API_KEY` the review degrades to the honest mechanical-only
abstention.
