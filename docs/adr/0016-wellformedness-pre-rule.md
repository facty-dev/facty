# ADR-0016 — R9: the well-formedness pre-rule (mechanical resilience)

**Date:** 2026-11-27
**Status:** decided (measured, committed as part of the default gate)
**Related:** [ADR-0015](0015-default-review-gate.md) (the default gate R9
extends), [ADR-0014](0014-abductive-base-layer.md) (abstention is part of the
verdict vocabulary)

## Context

The facty-bench artifact sweep (November 2026) re-validated the corpus
mechanically — `git apply` at the PR's base commit plus `node --check` on
every changed file — and found the first-generation mutant corpus was
itself broken: **39 of 108 jQuery cases could not be judged at all.**

| Family | Broken | Cause |
|---|---|---|
| M1 hollow test (18) | 18/18 fail `node --check` | the line-level assertion stripper replaced single lines mid-construct and orphaned closers |
| M3 untested behaviour (20) | 20/20 fail `git apply` | the fixed synthetic hunk never matched any base commit |
| originals (70) | 1/70 fail `git apply` | jq-5279 (rebase artifact) |

The lesson is not about the corpus. It is that a review gate WILL see
changesets that cannot parse — bad rebases, half-applied patches, mangled
merges — and judging them (ready or blocked, by rule or by LLM) is noise.
The honest answer is mechanical: **the changeset does not parse; block it,
name the file, spend nothing.**

## Decision

The gate gains **R9**, a deterministic pre-rule that runs before the
config-only exemption and before any sensing:

> Per code file in the diff (`.js`, `.ts`, `.py`, …), the delimiter delta
> of the added lines must equal that of the deleted lines. Since committed
> code parses, any mismatch means the post-patch file cannot parse.
> The orphaned-closer signature — added delta negative and unequal to the
> deleted delta — fires R9: verdict `blocked`, reason `R9`, the exact file
> and deltas named in the trace, and the sensing call is never made.

Implementation: [`src/facty/syntax.py`](../src/facty/syntax.py) (stdlib-only,
string/comment-aware balance lexer) wired into the `gate` op in
[`src/facty/cli.py`](../src/facty/cli.py). Zero LLM calls, zero test runs,
no repo checkout needed.

```
diff ──> R9 syntax-delta (mechanical) ──fire──> blocked/R9 (done, 0 tokens)
              │ pass
              ▼
        exemption check ──> R1 (hollow test) ──> R5 (sensed claim) ──> verdict
```

## Measured evidence

Across the three-repo corpus (~140 labeled cases, jQuery + Express + Django):

- **Zero false positives.** No legitimate merged PR trips R9. Positive
  deltas are legal (an opener closed in context), and a closer swap keeps
  `added == deleted`.
- **14 of 15 broken-syntax artifacts flagged** from the diff text alone.
  The 15th (jq-5625-m1) needs the parser tier: a live gate with a checkout
  escalates to `node --check` / `python -m py_compile` on the applied files
  — the same check as the bench sweep (`bench/syntax_check.py`).
- Families regenerated with balanced-span stripping and real-base hunks:
  37/37 now apply and parse; the executed harness confirms the hollow-test
  label mechanically (test passes without the fix).

## Consequences

- A broken changeset is blocked deterministically, with the file named —
  never silently passed, never judged on vibes, never sent to sensing.
- The sensing budget is never spent on unjudgeable input.
- The bench corpus is now mechanically verified end to end: labels are
  either true by construction AND machine-checkable, or excluded as
  `unlabelable` with the reason recorded in `expected.json`.
- Known gap: the evidence-only tier cannot detect a diff that fails to
  apply (no base to apply against). Live CI gates have the checkout and
  should run the parser tier first.
