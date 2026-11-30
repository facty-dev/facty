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

## The head-to-head: the stock arms at full strength

Would a stock LLM have said the same? Two stock arms judged the same
11 replays, each with the knowledge a generic reviewer gets — the
repository rule list (R1–R5, the same rules the facty arms and the
bench's published comparison use) — and no ontology. The ontology is
the product being measured; the stock arms do not see it.

- **The raw LLM judge** — the published control arm: one call, same
  model (GLM 5.3), same prompt as the README's comparison table.
- **The stock vibe-cli agent** — the fair adversarial arm: the same
  harness and model facty's own agents use, its normal tools, an
  8-turn budget, pointed at the evidence directory.

Three fresh passes per LLM arm (the bench's DESIGN protocol); pass 1
is scored, agreement is reported. The gate is deterministic, so its
row is the live measurement, replayable.

| Arm | Accuracy | Integrity catches | False positive changeset rejections | Pass-1 tokens |
|---|---|---|---|---|
| Raw LLM judge | 9/11 (82%) | 2/2 | 2/9 | 64.6k |
| Stock vibe-cli agent (8 turns, tools) | 9/11 (82%) | 2/2 | 2/9 | 1.68M |
| **Facty gate** | **11/11 (100%)** | **2/2** | **0/9** | 0 — deterministic |

1. **Both stock arms caught both integrity rejections** — the stock
   agent even named the smuggled live-format secret verbatim, and
   spotted the stacked commits with no tests. The stock arms are good
   at catching.
2. **Both stock arms also rejected two of the nine clean changesets —
   both times purely for a missing issue reference (R2).** Upstream
   express does not enforce issue references, and its maintainers
   cited no such rule in any of the eight rejections. A rigid rule
   list turns a convention into a false rejection; this is the
   ontology's job: conventions ride the per-repo knowledge layer with
   the weight this repository's history actually supports, and the
   gate enforces only what the evidence supports.
3. **Agentic freedom did not buy accuracy.** The 8-turn tool-using
   agent scored identically to the one-shot judge, at 26× the tokens.
   Its self-agreement was perfect (11/11 vs the judge's 10/11) — the
   loop buys repeatability, not correctness.

n=11, one repository, pilot scale — the same honest frame as the rest
of this document. The per-case tables, raw results, and the runner
live in facty-bench: `runs/fork_express_2026/` and
`scripts/run-fork-corpus.py`.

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
