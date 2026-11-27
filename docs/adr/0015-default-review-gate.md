# ADR-0015 — The default review gate: v14, the measured loop

**Date:** 2026-11-26
**Status:** decided (measured on three repos, committed as the default)
**Related:** [ADR-0013](0013-run-spectrum.md) (the run spectrum — v14 is the
`frozen` profile), [ADR-0014](0014-abductive-base-layer.md) (the base schema +
project ontology), [ADR-0003](0003-detective-dss-neurosymbolic-core.md)

## Context

facty-bench measured 15 pack iterations (v1–v15) against stock LLM baselines on
three repositories (jQuery, Express, Django), under two models (DeepSeek V4.1
Flash and GLM 5.3), on a 95-case rebalanced corpus with construction-based
labels. The winning architecture — v14 — is the one that survived every
adversarial comparison:

```
repo         stock acc   stock over-block   facty acc   facty over-block
jQuery       0.839       0.222              0.958       0.000
Express      0.893       2/30               0.967       0/30
Django       0.633       7/30               0.967       0/30
```

## Decision

v14 is the default review gate. Its pipeline:

```
┌─────────────────────────────────────────────────────────────────────────┐
│                    THE MEASURED LOOP (v14)                               │
│                                                                          │
│  ┌──────────────┐     ┌──────────────┐     ┌──────────────────────────┐  │
│  │  RESEARCH    │     │   SENSING    │     │     ADJUDICATION         │  │
│  │  (once/repo) │     │  (1 LLM call)│     │  (0 LLM, 2ms, replayable)│  │
│  │              │     │              │     │                          │  │
│  │  LLM reads:  │     │  Prompt has │     │  R5: description-diff   │  │
│  │  · tree     │      │  · title     │     │      mismatch (sensed)   │  │
│  │  · CONTRIB   │     │  · body      │     │      → onto.source scope │  │
│  │  · manifest  │     │  · diff(6k)  │     │                          │  │
│  │  · PR sample │     │  · 8 claims  │     │  R1: hollow test        │  │
│  │              │     │              │     │      (diff-executed)    │  │
│  │  Output:     │     │  Output:     │     │      → onto.test scope │  │
│  │  ONTOLOGY    │     │  8 booleans  │     │                          │  │
│  │  · src path  │     │  + source    │     │  EXEMPT: config-only    │  │
│  │  · test path │     │    spans     │     │      → onto.config      │  │
│  │  · framework │     │              │     │                          │  │
│  │  · priors    │     │  NO ontology │     │  Verdict:               │  │
│  │  · exemptions│     │  in prompt    │     │  ready / blocked /       │  │
│  │              │     │  (measured:  │     │  unproven + reason      │  │
│  │  Cached in   │     │   costs 13%  │     │                          │  │
│  │  .facty/     │     │   recall)    │     │  Trace: fact ids +       │  │
│  │  ontologies/ │     │              │     │  rule ids, replayable   │  │
│  └──────┬───────┘     └──────┬───────┘     └──────────────────────────┘  │
│         │                     │                                           │
│         ▼                     ▼                                           │
│  ┌──────────────────────────────────────────────────────────────────────┐ │
│  │  RULES read the ONTOLOGY (deterministic):                            │ │
│  │  · R5 fires only when onto.source.touches(diff_paths)                │ │
│  │  · R1 fires using onto.tests.assertion_tokens                        │ │
│  │  · EXEMPT fires when onto.config.is_config_only(diff_paths)           │ │
│  │  The ontology seeds the rules, NEVER the sensing prompt.              │ │
│  └──────────────────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────────────┘
```

## What the measurements proved (and what they rejected)

**Proven:**
- Ontology-scoped rules transfer across repos: v11 hardcoded → 0.714 on
  Express; v12 ontology-scoped → 0.967. Same rules, different ontology.
- Sensing stays clean: v13/v13c measured that injecting the ontology into
  the sensing prompt costs 13% recall (the model reads priors as permission).
- Data-entry exemption needs method-definition exclusion: `key: function()`
  is a method, not a data table entry (jq-5523-m1 was false-exempted).
- Executed checks beat narrated checks: v9's narrated absence → false blocks;
  v10's regex-executed → zero false blocks at 1.000 precision.
- The stock arm's over-blocking is structural, not intelligence: every model
  improvement (DeepSeek → GLM 5.3) lifted both arms, but the stock's
  over-block never dropped below 0.222 on jQuery or 7/30 on Django.

**Rejected:**
- More rules → worse numbers (v3: every added rule cost ~12pts accuracy)
- Agent scaffolding → no accuracy gain, 2× tokens (v4/v5 self-critique/scratchpad)
- Ontology in the sensing prompt → 13% recall loss (v13/v13c)
- Slim sensing (1 claim, 3k diff) → 20pt recall loss, not worth 64% savings (v15)

## The remaining gaps, stated honestly

- 3 M1 hollow-test misses on jQuery: all corpus construction artifacts
  (the mutation generator produces syntactically invalid JS at the base
  commit; the revert-and-run harness correctly refuses to label them)
- The 4-axis trial rule (win 3+ per case, no accuracy/risk loss) passes only
  ~8/56 cases because it demands beating per-case, not matching
- The tool-wielding 3-turn stock agent designed in trials.py has never been
  fielded; all comparisons are against the one-shot model with the same
  frozen evidence
- Merge-based labels carry ~32% social contamination (the adjudication
  review measured this); executed ground truth (the CI-red corpus) exists
  but hasn't been benchmarked at scale
