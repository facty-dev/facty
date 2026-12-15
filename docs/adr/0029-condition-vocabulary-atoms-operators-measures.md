# ADR-0029: The condition vocabulary — atoms, operators, and thresholds as data

**Status:** accepted (2026-12-15). Specifies §4.1 of
[REASONING-SYSTEM.md](../REASONING-SYSTEM.md) and closes the note left open in
[ADR-0028](0028-engine-internals-one-matcher-three-modes.md).

## Context

A rule's `when` list is a set of conditions, and a condition today is a triple plus
a value: `subject, predicate, values {string|bool|number}`, with an optional `var`
and an optional compare-across pair. Two consequences follow, and they arrived from
different directions in the same week.

**Nothing can compare against a threshold.** A condition asks whether a predicate
holds a given value. It cannot ask whether a number is above one, so complexity
never reaches the rules: the only thresholds in the codebase are two constants in
`crates/xtask/src/main.rs` (`MAX_CYCLOMATIC`, `MAX_COGNITIVE`), and the ratchet
that uses them sits beside the reasoner rather than inside it.

**Nothing can be recursive.** Every condition is single-hop, so a transitive
relation — imports, call graphs, which tests reach a function — has no expression
at all. That is the gap ADR-0027 named when it put recursion into the vocabulary
and ADR-0028 named again when it gave `closure` its own mode.

Both gaps are the same absence: the vocabulary has one operator and no variables
across atoms, so it can only ever read one fact at a time.

## The decision

**1. An atom replaces a condition.** One shape for `when` and `then`:

```
atom  { subject, predicate, op, value | var, negated? }
```

`subject` and `predicate` hold either a constant or a variable written `?name`. Two
atoms sharing a variable join, which is what makes a rule read two facts at once
and what makes `closure` possible over relations declared by rules.

**2. Eight operators, spelled as words.** Plain words over symbols, per rule 10:

| Operator | Applies to | Meaning |
|---|---|---|
| `equals`, `not_equals` | any scalar | value comparison |
| `absent` | any | the predicate holds no value for the subject |
| `matches` | string | RE2 match, the semantics the gate already uses on diffs |
| `above`, `at_least`, `below`, `at_most` | number | magnitude comparison |

A comparison whose value is not of the operator's type is a validation error, not a
silent `false`.

**3. A threshold is an operand, and it may be declared rather than literal.** Two
forms, one field:

```json
{ "subject": "?f", "predicate": "cyclomatic", "op": "above", "value": 15 }
{ "subject": "?f", "predicate": "cyclomatic", "op": "above", "measure": "cyclomatic" }
```

The second resolves through the ontology's `measures` table, which carries the
number, the sample and the source:

```json
"measures": { "cyclomatic": { "at": "p90", "value": 15, "sample": 1240,
                              "source": "codemetrics 0.13.0" } }
```

A literal is right when the threshold is the point of the rule. A declared measure
is right when the threshold is calibration, because then a new analyser re-baselines
by editing an artifact rather than recompiling, and the decision can cite where the
number came from.

**4. Negation is stratified, and that is checked at load.** `negated: true` is
allowed only where the resulting rule set is stratifiable: no cycle through a
negated edge. A set that cannot be stratified is an error naming the cycle, never a
silent evaluation order.

**5. No function symbols, no aggregation, in version 1.** Constants only, so the
Herbrand universe is finite and closure terminates. Aggregation reducers are staged
outside a recursive term when they arrive, which is why they are absent rather than
awkward here.

**6. The rule artifact carries a `schemaVersion`.** Version 1 is what exists today:
equality atoms, no variables across atoms. Version 2 adds operators, joins and
measures. A loader reads both, so signed packs keep loading while the factory moves
on, and an old engine refuses a version it does not know rather than misreading it.

**7. Validation extends `problems()`.** A rule set is rejected when it names an
unknown operator, applies a numeric operator to a non-numeric predicate, uses a
variable in `then` that no `when` atom binds, shares a variable with a negated atom
that cannot be bound first, cannot be stratified, references a measure the ontology
does not declare, or references a measure whose `source` does not match the source
of the facts it will read.

The last two are the ADR-0028 requirement made concrete: a threshold calibrated
against one analyser must not silently apply to another's numbers.

## Consequences

The vocabulary becomes expressive enough to hold both gaps, and the engine's three
modes stop being special cases. Forward evaluation joins on shared variables;
backward evaluation returns an unbound atom as a **gap**, which is exactly what a
`Question` records, so question opening needs no separate mechanism. `closure`
evaluates the same atoms to a fixpoint over a recursive rule.

The cost lands in three places. The matcher gains a join and a stratification pass,
which is the price of variables and is why ADR-0028 insisted the matcher be one
implementation. Pack authors gain a vocabulary with types, so a pack can now be
wrong in more ways, and `problems()` has to keep up. And the ratchet stops being a
constant in Rust and becomes a declared measure, which is a change to
`xtask`'s lint path as well as to the gate.

Existing packs do not change. Version 1 rules are a subset of version 2 atoms, and
the loader accepts both.

## Validation

- A transitive closure (imports) is expressed as a rule and computes the same reach
  set as a hand-written test, twice, byte-identical.
- A threshold rule over a declared measure fires at the declared number and not one
  below it.
- A rule that applies `above` to a string-valued predicate is rejected at load with
  a message naming the rule and the predicate.
- An unstratifiable rule set is rejected, naming the cycle.
- A measure whose source disagrees with the facts it reads is rejected.
- Version 1 and version 2 packs both load, and a version 3 pack is refused by name.

## Related Decisions

[ADR-0028](0028-engine-internals-one-matcher-three-modes.md) (the matcher this
extends, and the note this closes), [ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md)
(recursion belongs to the vocabulary), [ADR-0006](0006-bundle-trust-spine.md) (the
packs that carry rules), [ADR-0024](0024-a-judgement-is-claims-and-falsifiers.md)
(what a rule's conclusion becomes).

## Revision History

- 2026-12-15 — created, defining atoms, operators, declared measures and stratified
  negation.
