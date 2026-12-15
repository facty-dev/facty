# ADR-0028: Engine internals — one matcher, three modes, naive until measured

**Status:** accepted (2026-12-14). Specifies the engine side of
[ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md).

## Context

ADR-0027 settles what the substrate is: facts and rules as data, the orchestrator
owning abduction, entailments as a cache, Postgres as the operator projection. It
leaves open how the orchestrator reaches the facts and rules, which is the part
that determines whether the thing can be built in one crate or five.

Abduction has a shape that pushes in two directions at once. Generating candidate
explanations is data-driven: evidence arrives, and whatever it enables should fire.
Grounding a candidate is goal-driven: given a hypothesis, what evidence would
settle it? A third need appears as soon as rules can be recursive: some relations
are defined by reachability, and asking about them means computing a fixpoint.

The question this ADR answers is whether those are three engines. They are not,
and the reason is that forward and backward evaluation are the same rule set read
in two directions, which means the two can share one matcher and one semantics.

## The decision

**1. Two indexes over one rule set.** At load, build both:

| Index | Key | Value | Serves |
|---|---|---|---|
| forward | predicate | rules whose `when` mentions it | discovery |
| backward | predicate | rules whose `then` concludes it | questions, and `why` |

They are duals, so a second implementation of rule semantics never appears. The
orchestrator drives; it is not forward-first or backward-first.

**2. Three modes behind one interface.** The reasoner never sees a strategy.

```rust
trait Matcher {
    fn assert(&mut self, facts: &[Atom]) -> Result<(), MatchError>;
    fn retract(&mut self, facts: &[Atom]) -> Result<(), MatchError>;
    /// Discovery: every activation the current facts enable, in agenda order.
    fn forward(&mut self, budget: StepBudget) -> Result<Vec<Activation>, MatchError>;
    /// Grounding: the gaps that would settle a goal, as rule/premise pairs.
    fn backward(&self, goal: &Atom) -> Result<Vec<Gap>, MatchError>;
    /// Recursion: the fixpoint of one relation.
    fn closure(&mut self, relation: &Predicate) -> Result<Vec<Atom>, MatchError>;
    fn derivations(&self) -> &[Derivation];
}
```

`forward` and `closure` are the modes a Rete network or a Datalog engine would
recognise. `backward` is the same rules traversed from their conclusions. Nothing
in the interface names a strategy.

**3. Naive is the default, and the strategy is not a decision.** No alpha or beta
memories, no delta propagation, no agenda persistence. Each turn re-derives from
the asserted facts. This is a deliberate choice about moving parts rather than
about performance: a naive matcher has one semantics, is trivially deterministic,
and can be tested against fixtures without instrumenting a network.

**4. Incrementality is added in an order that preserves the interface.** If
measurement says the naive path is too slow, the order is:

1. predicate indexes for matching — no semantic change at all;
2. semi-naive deltas in `closure` only, since recursion is where naive explodes;
3. alpha and beta memories with retraction, which is the Rete step and the one
   with real machinery.

Each step keeps the trait identical, so a strategy change is never an interface
change, and the trace stays comparable across them.

**5. Constraint solving lives in `select`, never in the matcher.** Elimination and
support constraints are linear guards and stay as they are. The combinatorial
problem is test selection: the smallest set of questions that separates the
surviving hypotheses. The first implementation is greedy, which is within a
logarithmic factor of optimal and usually identical in practice. A solver goes
behind the same interface only when the hypothesis space is large and the tests
are expensive.

**6. The four invariants.**

- **One matcher.** Forward and backward read one semantics. Two implementations
  drift, and a question then asks for what the forward pass can never produce.
- **Triples, no function symbols.** Constants only, so the Herbrand universe is
  finite and closure terminates. Structured terms are the one addition that can
  make the engine diverge.
- **A total agenda order** — salience, then specificity, then rule id, then sorted
  premise ids. The firing sequence is a property of the artifacts, not of a hash
  map.
- **Re-derive before propagating.** Backward is stateless and cheap; forward keeps
  no memory until step 3 above. A re-derivation per turn is what makes the run
  replayable.

## Consequences

The engine grows one type and three methods, and the orchestrator grows a loop
rather than a strategy layer:

```
forward   propose candidates
guard     eliminate the falsified
backward  the gaps per survivor      → Questions
select    the cheapest set that separates them
          ask, and the answers become facts; forward again
```

Each cycle writes derivation rows, so the trace is the loop's history rather than
a reconstruction after it. `why` becomes a backward walk, which means the answer
to "why this verdict" is computed on demand instead of materialised eagerly.

The cost of naive is real and worth stating plainly: a full re-derive is linear in
facts times applicable rules, and a large code index makes both numbers big.
Batching the closure rather than firing per asserted fact is the first mitigation,
and it is a change of call pattern rather than of structure.

The strategy question stays open on purpose. Whether the matcher is a hand-written
naive evaluator, a semi-naive one, or a library behind the trait is a reading of
measurements, and the trait exists so that reading can change without the
orchestrator noticing.

## Validation

- The same rule set, evaluated forward to fixpoint and backward from a goal,
  produces the same gaps: a test that asserts the two indexes agree.
- A recursive relation (imports, or tests reaching a function) computes the same
  closure twice, byte-identical after canonical ordering.
- The agenda order is stable across runs and across a randomized insertion order
  of the same facts.
- A `budget` exhausted mid-derivation returns partial results and says so, rather
  than appearing to have finished.

## Performance policy

Naive is acceptable until a measurement says otherwise. The reference points to
measure, in order of how quickly they will be hit:

| Workload | Threshold worth investigating | First response |
|---|---|---|
| One abduction cycle on a case pack | 100 ms | predicate indexes |
| Closure over a code index of order 10⁵ edges | a few seconds | semi-naive `closure` |
| Full re-derive where a turn only adds a few facts | noticeable against the test loop | memories and retraction |

A regression against `cargo xtask test`'s budget is the practical signal, because
the repository's own loop calls the engine more often than anything else does.

## Note for later (2026-12-14): measures, thresholds and cost

**Update (2026-12-15):** the vocabulary half of this note is decided — atoms,
operators and declared measures are in
[ADR-0029](0029-condition-vocabulary-atoms-operators-measures.md). What stays open
is whether a non-code domain adopts a measure first, and whether cost enters
`select`.

Not decided here. Recorded so the observation is not lost.

Complexity does not currently reach the rules at all. The only thresholds in the
system are two constants in `crates/xtask/src/main.rs` (`MAX_CYCLOMATIC = "15"`,
`MAX_COGNITIVE = "30"`), `facty-gate/src/ontology.rs` has no notion of a
threshold, and no corpus rule compares a measure. So the ratchet is a check
written in Rust that sits beside a reasoner rather than being reasoning the
reasoner does, and it cannot be re-baselined without a rebuild.

Two mechanisms would let it generalise beyond code, and neither is specific to
complexity:

**Calibrated measures.** The ontology already carries `priors: {claim, rate,
sample, source}`. Extending a prior to cover magnitudes as well as proportions
turns a ceiling into data — the ninetieth percentile of this repository, with a
sample and a source — so a new analyser re-baselines by editing an artifact
rather than recompiling.

**Cost in `select`.** Choosing the cheapest discriminating test already needs a
cost function. Complexity is one; a lawyer's hour or a lab test's price is
another. Sourcing `cost(test)` from facts makes "do not ask for the worst function
first" and "do not order the expensive deposition first" the same rule.

Both need the same missing piece: the condition vocabulary is single-hop equality
today, and a threshold comparison wants an operator, which is the same gap
recursion exposed from another direction.

One requirement if this is ever picked up: key a threshold by the analyser that
produced the number. Facts already name their tool and version, and a ceiling
calibrated against one analyser will silently mean something else under another,
because the definitions differ.

The parsers stay out of this. They sit behind the sensor contract, so the rule
layer sees only `subject, predicate, value`, which is what the linkage principle
in ADR-0027 asks for.

## Related Decisions

[ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md) (the substrate
this specifies), [ADR-0029](0029-condition-vocabulary-atoms-operators-measures.md)
(the atoms these modes evaluate), [ADR-0024](0024-a-judgement-is-claims-and-falsifiers.md) (claims,
falsifiers, survivors), [ADR-0013](0013-run-spectrum.md) (how much of a run a
model may influence), [ADR-0003](0003-detective-dss-neurosymbolic-core.md) (no
model in the verdict path).

## Revision History

- 2026-12-14 — created, specifying the matcher interface and the three modes.
- 2026-12-14 — recorded the measures, thresholds and cost observation as open.
