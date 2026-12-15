# ADR-0031: A number that reaches the verdict names its reference class

**Status:** accepted (2026-12-15). Restricts `Fact.confidence` and removes
model-supplied scores from the verdict path.

## Context

`Fact.confidence` is a float, and everything reads it. A mechanical fact carries
`1.0` with a source naming the tool; a fact a model read carries whatever number
the model returned, and the orchestrator multiplies, ranks and thresholds with all
of them equally.

That is unsound, and the reason is statistical rather than linguistic. A
probability is a frequency over a reference class: of cases that looked like this,
what fraction turned out so. For a sensor, the class and the denominator are
understood — the analyser counted lines and branches, and `1.0` means "counted",
not "certain". For a language model there is no reference class available to us.
We do not know the distribution of its training data, we do not know its
calibration curve, and a `0.9` it emits is a token that follows other tokens
rather than an estimate of a frequency. Two such numbers are not comparable, and
averaging them produces a number that looks like knowledge.

The product's claim is that a verdict replays and that a claim it could not read
is `unproven`. A float that cannot show its denominator breaks the first and
quietly overrides the second.

## The decision

**1. A number is arithmetic-legal only if it names its reference class.** Two
kinds qualify:

- **observed** — counted over a stated sample by a stated tool:
  `{"value": 0.83, "kind": "observed", "sample": 214, "source": "calibrate-prs 2026-12-14"}`;
- **derived** — a deterministic function of legal numbers, with the function named.

Anything else is a statement rather than a number and may not enter a score, a
threshold, a ranking or a constraint.

**2. Model output is categorical.** For each proposition a model is asked about,
it returns a direction, the span it read, and one sentence of reasoning:

```json
{ "direction": "supports", "strength": "moderate",
  "span": "…signed by Acme Ltd…", "rationale": "the signature block names the party" }
```

`direction` is `supports`, `refutes`, `unknown` or `unread`. `strength` is `weak`,
`moderate` or `strong`. Ordinal is acceptable because ordering things it read is
what a model does acceptably, while producing a frequency is not.

**3. The fact schema splits.** A model-read fact carries no `confidence` at all;
it carries an `assertion` of the shape above, plus the evidence span. A sensor fact
keeps `confidence` because it is counted. `problems()` and the schema reject a fact
that has both, and reject a `confidence` whose `source` names a model.

**4. Calibration is a factory activity, not a call.** To turn model judgements into
a rate, measure them against a labelled corpus — the seeded-defect corpus and
`calibrate-prs` exist for this — and record the result in the ontology's `priors`
as `{claim, rate, sample, source}`. That is the only path from a model to a number
the verdict may use, and it always carries the sample size that produced it.

**5. The decision document distinguishes them.** A number in a `Decision` names
whether it was observed, derived, or an assertion it declined to score. A reader can
therefore tell "measured" from "the model thought so" without consulting the engine.

## Consequences

`1.0` becomes a meaningful value: it means counted, and nothing else does. Any place
that ranked hypotheses by model confidence has to be rebuilt on ordinals plus the
cost of the test that would settle the question, which is where the effort belonged
anyway.

The model surfaces get simpler and cheaper to audit. A categorical answer with a
span is cacheable under the same prompt hash, comparable across models, and
checkable by a person without a statistics argument. It is also harder for a model
to bluff, because a span is either in the document or it is not.

The cost is a lost tiebreaker. When two survivors are supported by equally strong
assertions, the engine can no longer separate them with a decimal; it separates them
by which question is cheaper, or it reports both and says why. That is a worse user
experience in a narrow case and a better one everywhere else.

One migration follows: existing sensed facts with a model-supplied float are
re-read as `assertion.strength` on the nearest ordinal, and their `confidence`
becomes absent. Doing that silently would be the exact mistake this ADR forbids, so
the re-read is recorded per fact in the sensor census.

## Validation

- A fact with `confidence` and a model `source` is rejected at load.
- A decision that cites a rate without a `sample` fails `problems()`.
- A replay of a case whose facts are all categorical produces a byte-identical
  decision; no float path is reachable without an `observed` or `derived` label.
- A model call that returns a float where a direction was expected is refused and
  asked once more, then reported `unread` rather than coerced.

## Related Decisions

[ADR-0024](0024-a-judgement-is-claims-and-falsifiers.md) (a claim whose falsifier was
never evaluated is `unproven`, which this extends to numbers),
[ADR-0026](0026-facty-coordinates-the-model-is-a-client.md) (the model as a client),
[ADR-0029](0029-condition-vocabulary-atoms-operators-measures.md) (declared measures,
which are observed by construction),
[ADR-0003](0003-detective-dss-neurosymbolic-core.md) (no model in the verdict path).

## Update (2026-12-15): what a number may do, which is less than deciding

A follow-up question asked the right thing: what happens on the first day, when there
are no settled outcomes to measure and no neighbours to retrieve? The answer this ADR
was missing is that the statistical route was never the load-bearing one.

Three grades of justification now name themselves, and only one of them can eliminate:

| Grade | From | Day one | May eliminate | May order |
|---|---|---|---|---|
| deduced | an ontology rule plus facts, with a falsifier evaluated | yes | **yes** | yes, by survival |
| measured | a rate with a sample, from settled outcomes or a labelled corpus | only with a synthetic corpus | no | yes |
| stated | a person's judgement, labelled as theirs | yes | no | yes |

**Only a fired falsifier retires a hypothesis.** A number may reorder the questions
worth asking, and that is the power history is actually good at. A rule that discards
on a score is rejected by validation rather than argued with in review.

That is what keeps a cold-start deployment sound rather than degraded: a pack whose
rules carry falsifiers can judge before any history exists, and the decision names the
grade that carried each hypothesis. Statistics improve ordering, not decisions.

The synthetic corpus is the honest middle path between no numbers and invented ones.
The seeded-defect corpus supplies a rate with a sample, the source names it as
synthetic, and nobody mistakes it for production evidence.

## Revision History

- 2026-12-15 — created, separating observed numbers from model assertions.
- 2026-12-15 — added the three grades of justification: only a fired falsifier
  eliminates, and statistics order questions rather than decide them.
