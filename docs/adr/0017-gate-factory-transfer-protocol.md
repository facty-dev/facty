# ADR-0017 — The gate factory: transfer protocol for any repository

**Date:** 2026-11-28
**Status:** decided (live-calibrated on jquery; the bench proves all three repos)
**Related:** [ADR-0015](0015-default-review-gate.md) (the v19 gate),
[ADR-0016](0016-wellformedness-pre-rule.md) (R9),
[ADR-0014](0014-abductive-base-layer.md) (the ontology),
[ADR-0013](0013-run-spectrum.md) (the run spectrum)

## Context

The v19 gate scored perfect verdicts on facty-bench's three-repo corpus
(jQuery 1.000/1.000/1.000/0.000 on the holdout; Express and Django 30/30
each). But a gate that only works on the repos it was measured on is a
press release. The question this ADR answers: what makes the gate
**reproducible and transferable to any repository**, with the night's
measured lessons as structural invariants rather than bench-specific
tuning?

## Decision

The gate ships with a four-step transfer protocol:

```
     ┌──────────────────────────────────────────────────────────────┐
     │  1. RESEARCH    ./facty research <repo>                       │
     │     one LLM call (cached): tree + CONTRIBUTING + manifest    │
     │     + merge history → ProjectOntology (committed JSON)        │
     │                                                              │
     │  2. CALIBRATE  ./facty gate-calibrate <repo>                  │
     │     sample merged PRs; gate each; report the false-block rate │
     │     Merged PRs are presumptively ready → the blocked count   │
     │     is a LABEL-FREE misfire measurement for THIS repo         │
     │     iterate (fix ontology/rules) until the blocked set is     │
     │     empty or every block is defensible on inspection         │
     │                                                              │
     │  3. GATE       ./facty gate <case> --repo <repo>              │
     │     the v19 pipeline under the ontology                      │
     │                                                              │
     │  4. REPLAY     FACTY_SENSE=cache → same committed inputs,    │
     │     byte-identical verdict, no LLM call                      │
     └──────────────────────────────────────────────────────────────┘
```

Calibration is the key move: it needs no labeled corpus, no mutants, no
annotators — just the repo's own merge history. A repo whose recent
merged PRs pass the gate is calibrated; the ones that don't print their
traces for triage. Live result on 2026-11-28: 8/8 jquery merged PRs
ready, 0 blocked.

## The invariants (measured, not preferred)

Every one of these was measured on the bench before it became structure:

1. **Mechanical before probabilistic.** R9 and the config exemption run
   before any sensing; a broken changeset never reaches the LLM
   (measured: zero false positives across ~140 labeled cases).
2. **Per-claim sensing, rule-side aggregation.** Sensing returns
   per-file booleans; the deterministic rules do every AND/OR. An
   aggregate question lets the model rationalize over a smuggled hunk —
   measured twice (jq-5466-m3 answered true on the aggregate).
3. **The ontology seeds rules, never prompts.** Injecting the ontology
   into the sensing prompt cost 13% recall — the model reads priors as
   permission. Enforced structurally: the sensing layer receives only
   generic prompt templates.
4. **Askability is mechanical.** Whitespace/comment-only hunks are not
   askable (a one-blank-line wrapper change was pedantically
   false-blocked); per-file hunk budgets guarantee the change under
   judgment is visible in the prompt.
5. **Label hygiene is part of the benchmark.** The measured gate is only
   as honest as its ground truth; calibration over merged PRs extends
   the same discipline to repos with no corpus.

## Consequences

- `gate_decision(case_dir, onto)` is the engine surface: a function of
  (evidence, ontology, sensing cache). The CLI, calibration, and future
  CI hooks all call it.
- A verdict is replayable when three artifacts are committed: the case
  evidence, the repo ontology JSON, and the sensing cache. This is the
  audit trail contract — no LLM in the replay path.
- The calibration report includes ontology hit-counts across the sample:
  zero source/test hits means the research phase mis-induced the
  patterns for this repo, visible before it matters.
- Known gap: calibration samples merged PRs, which skew "ready"; a repo
  with sloppy merges may show blocks that are the gate being RIGHT.
  Every blocked case prints its trace precisely so a human can tell.
