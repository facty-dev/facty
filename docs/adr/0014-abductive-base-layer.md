# ADR-0014 — The abductive base layer in the TerminusDB schema

**Date:** 2026-11-25
**Status:** decided (implemented, adversarial tests in `tests/test_rivalset.py`)
**Related:** [ADR-0003](0003-detective-dss-neurosymbolic-core.md) (the core —
this is its data layer), [ADR-0013](0013-run-spectrum.md) (which half of the
loop may be probabilistic), ADR-0009 (queries on the deterministic side).

## Context

The benchmark benchmarked us. A checklist pack — five independent rules, each
firing on its own condition — degenerated into one rule that fired rarely and
stayed silent on 58% of cases (facty-bench, E1v6). Meanwhile an adversarial arm
built on rival elimination was far better at naming *why* (reason hit 0.577 vs
0.417) but refused to decide a third of cases, honestly, because the rival set
did not cover them.

The lesson: an abduction is not a checklist. It is a **ratchet** between two
different kinds of inference, and neither one alone is worth anything:

> **Induction** (the LLM senses): messy evidence → typed facts — probabilistic,
> cheap to produce, expensive to trust.
>
> **Deduction** (the rules engine / WOQL): facts → derived facts, eliminations,
> rankings — deterministic, free to re-run, blind without good facts.

Ratcheting means each turn commits induction's output as typed state, then
deduction closes over it and computes the next discriminating test, which
induction goes and performs. Every notch holding because it is committed — the
loop can only move forward.

The schema had no way to say any of this. Hypotheses had no rival set; tests
were strings, not links; and the investigation itself — the one thing both
halves need to see — was not modelled anywhere.

## Decision

Two classes in the base schema, both carrying **document links**, not string
sets:

- `RivalSet` — `question`, `exhaustive: declared|unknown`, `members` →
  `Hypothesis` **links**. Matrix of explanations of which exactly one holds.
- `Test` — `description`, `kind`, `cost`, `executedBy` (an ops-layer tool
  *name*, deliberately not modelled — execution is not ontology),
  `separates` → `Hypothesis` **links**.

Storing relations as links rather than `xsd:string` sets is the whole point of
the base layer: relations as strings cannot be traversed by WOQL `path()`, and
our own deps log records that path queries are TerminusDB's one native
recursion construct. Links make "which tests separate the surviving rivals"
a query rather than a loop.

The stopping rule is four lines, recorded here so it can be tested rather than
remembered:

```
SUFFICIENCY:
  decide     exactly one hypothesis survives, its rivals eliminated by evidence
  investigate  several survive and some test separates them -> return that test
  unproven    survivals with no separating test available -> say so, name the gap
  invalid     nothing survives -> the rival set is broken; a pack bug, not a verdict
```

## Consequences

- Hash-keyed classes are addressed by materialised `@id`, not by their human
  string id — a link to `Hypothesis/H1` fails the schema gate as an untyped
  reference. `tests/test_rivalset.py` exists because of exactly that mistake.
- A checklist pack remains expressible (a rival set of one is degenerate but
  legal); nothing forces abduction, the sufficiency rule only rewards it.
- `Test.executedBy` is a name string, so a test cannot express a tool *chain*.
  Multi-step tests should live in the turn dispatcher, not the schema; revisit
  if profiles start needing them.
