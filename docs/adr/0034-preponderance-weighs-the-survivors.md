# ADR-0034: Preponderance weighs the survivors; falsification removes them

**Status:** accepted (2026-12-15). Corrects the over-claim in
[REASONING-SYSTEM.md](../REASONING-SYSTEM.md) §5.2 that resemblance is never a reason.

## Context

§5.2 said resemblance is never a reason, to stop a verdict resting on "similar to pull
request #48". That is too strong, and the correction comes from evidence practice
rather than from taste: analogy to past cases is evidence everywhere it is used. It is
weak evidence, it is rebuttable, it ages, and it is weighed against other kinds rather
than trusted alone.

What the rule was reaching for is real, though. Two operations are being confused:

- **removal** — a hypothesis stops being a candidate;
- **selection** — among the candidates that remain, which one the verdict reports.

Falsification does the first. Nothing in a number or an analogy can unseat a hypothesis
by itself; only evaluating a falsifier can. But once several survive, something has to
choose, and choosing by weighing evidence is exactly what a *standard of proof* is for.

The legal vocabulary earns its place here because it already separates the things this
design needs separated: admissibility versus weight, the burden of proof, the hierarchy
of sources, corroboration, and the fact that precedent is binding until distinguished.

## The decision

**1. Falsification removes; preponderance selects.** Elimination keeps its rule
unchanged: only a fired falsifier retires a hypothesis (ADR-0031). Among survivors, the
verdict is reached on the balance of admitted evidence, and it says which standard it
applied.

**2. Evidence is admissible only with provenance, and then it is weighed.** A claim is
admitted when it names a source and a span and belongs to a class. Weight is a property
of the class, declared in the ontology, not asserted per case.

| Class | What it is | Can establish a fact | Can eliminate |
|---|---|---|---|
| **direct** | a measurement by a named analyser, or a span retrievable in the artifact | yes | no |
| **corroborated** | direct evidence confirmed by an independent source, after deduplication | yes, more weight | no |
| **expert** | a model's reading, with the span it read | yes, less weight than direct | no |
| **custom** | structural similarity to settled work products, with recency decay | no, on its own | no |
| **hearsay** | a summary or a restatement of a source not in the record | no | no, and it may only prompt a question |

**3. The standard is named, and it is preponderance.** A merge gate decides whether a
change is more likely safe than not; that is the civil standard, not proof beyond
reasonable doubt. A verdict states the class weights it used, the arithmetic, and
whether the result cleared the standard — a reader can then disagree with a weight
rather than with an opaque score.

**4. Time is a declared decay, not a hunch.** Custom weight falls with the age of the
precedent and with drift in the paths it touched, so a similarity from a year ago across
files that have since changed counts for little. The decay curve is a field in the
ontology with a source, not a constant in code.

**5. Corroboration counts independent sources, and independence is deduplicated.** Two
documents are two sources only if they are not one document quoted twice, which is why
near-duplicate collapsing precedes counting (ADR-0033 rule 6). Two derivations of the
same premise set are one argument, not two.

**6. The burden sits with the claim.** A hypothesis with no admitted evidence fails the
standard and reports `unproven`. It is never silently outvoted by a well-evidenced
neighbour, because the neighbour is about a different change.

**7. A model cannot promote its own class.** A model's reading is `expert` by
construction, its span is checked against the artifact, and its class weight comes from
the ontology. It cannot assert that it is direct evidence, and `problems()` rejects a
fact whose declared class does not match its provenance.

## Consequences

The verdict becomes an argument with a burden and a standard, which is what a reviewer
can audit: these grounds, these weights, this arithmetic, this outcome. That is more
work than a score, and it is the only version that survives being read by a person who
disagrees.

Reproducibility needs the weights and the corpus snapshot in the index key, since a
selection that depends on a weight depends on the version of the ontology that declared
it. That is already how the key works, so nothing new is required — but a weight change
is an ontology change, and it invalidates an index rather than adjusting an answer.

The cost is that the class weights are a judgement, made once, in the ontology, by a
person. That is deliberate: a declared weight with a source can be argued with, and an
undeclared one cannot. It also means every domain that cares must calibrate its own
weights, which the seeded-defect corpus can do.

What does not change: nothing about this licenses a model to decide. The engine still
weighs; the model still only reads.

## Validation

- A hypothesis eliminated without a fired falsifier is a validation error.
- A decision that uses a class with no declared weight is rejected, naming the class.
- Recency decay is deterministic given the timestamps and the declared curve.
- A fact whose class disagrees with its provenance is rejected.
- A replay with the same key, weights and corpus reproduces the selection.

## Related Decisions

[ADR-0031](0031-numbers-name-their-reference-class.md) (which numbers are legal, and why
falsification alone removes),
[ADR-0033](0033-retrieval-is-evidence-not-confidence.md) (custom is retrieval, and
retrieval is not confidence),
[ADR-0024](0024-a-judgement-is-claims-and-falsifiers.md) (claims, falsifiers, survivors),
[ADR-0029](0029-condition-vocabulary-atoms-operators-measures.md) (declared measures, of
which weights are one more kind).

## Revision History

- 2026-12-15 — created, separating removal from selection and giving evidence classes
  declared weights.
