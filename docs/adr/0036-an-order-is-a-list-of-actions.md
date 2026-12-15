# ADR-0036: An order is a list of actions, derived and licensed

**Status:** accepted (2026-12-15). Specifies the `order` section of
[ADR-0035](0035-the-verdict-reads-as-a-judgment.md).

## Context

ADR-0035 gave the decision an `order` section and made it the thing that turns a verdict
into an instruction. Written as prose it is still a hand-written part of a document that
claims to be derived, and today the actions are chosen by invocation: `comment: bool` in
`crates/facty-cli/src/main.rs`. Policy on the command line is not in the pack, not
auditable and not replayable.

A rule firing and an order executing do resemble each other: both are "given this state,
do that". The resemblance is worth taking, because it moves the action set into the same
rule set that produces the verdict — but only structurally. A firing is a derivation; an
execution is a side effect, and a side effect may not happen inside the thing that has to
replay.

A real order also has several elements — specific performance *and* payment, or a comment
*and* a label *and* a merge — which the single-action model does not carry.

## The decision

**1. The engine derives an action set; it never performs one.** Rules conclude
`action(verb, target, params, reason)` exactly as they conclude anything else, so each
element has a derivation behind it and appears in the trace. The `order` section is a
rendering of that set, which means the judgment cannot disagree with what the system does.

**2. An element is typed, and carries its own licence.** The shape:

```json
{ "verb": "comment", "target": "facty-dev/facty#51",
  "params": {"body": "…"},
  "reason": "issue 0 held; the risk claim was retired by a test in the diff",
  "licence": "pack:review-gate@1.2.0",
  "idempotencyKey": "sha256(decision-id, verb, target)" }
```

**3. Verbs come from the forge surface, and each has a reversibility.** A starter set, not
a closed one:

| Verb | Reversible | Who may license it | Idempotent by |
|---|---|---|---|
| `comment` | append-only, treated as not | the pack — it is how the gate speaks | decision id + body hash |
| `add_label`, `remove_label` | yes | the pack | verb + label + target |
| `mark_ready`, `mark_draft` | yes | policy | verb + target |
| `close`, `reopen` | yes | policy | verb + target |
| `approve`, `request_changes` | dismissible by a maintainer | policy | verb + target |
| `merge` | **no** — a revert is a new commit | constitution or the auto-merge policy, never a pack | verb + target + head |

**4. Irreversible verbs split into recommend and execute.** A pack may always conclude
`recommend_merge`, which is a statement; it may conclude `merge` only when the policy layer
in force licenses it. That keeps the rule that merging is a person's decision or the
auto-merge policy's, while still letting a verdict say what it thinks should happen.

**5. An order is a sequence with declared dependencies and exclusions.** Elements are not a
bare set: `comment` precedes `merge` so the record is on the pull request when it lands;
`merge` and `close` are mutually exclusive; `mark_draft` and `mark_ready` are mutually
exclusive. A pack that orders both of an exclusive pair is rejected at load, not resolved by
guessing.

**6. Execution lives outside the engine, and partial failure is per element.** An executor
takes the action set, checks the licence against the layer in force, performs each element
with its key, and records `done`, `skipped: already done`, `failed` or `blocked: not
licensed`. A failure carries a severity — harmless, recoverable, or needs a person — and one
failed element does not retract the others.

**7. Capability is checked, not assumed.** A rule may not fire a verb its layer does not
license: `problems()` rejects a pack that declares `merge`, or a policy that declares a verb
above its own level. This is *ultra vires* (§3.1) applied to actions.

## Consequences

Auto-merge stops being a flag and becomes a policy artifact: a layer that says which verbs
it licenses, under which conditions, with a source. That is auditable, reviewable, and
replayable in a way a command line never was.

The comment becomes derived too, which removes the last hand-written section of a decision
and makes the three renderings (comment, page, CLI) agree by construction.

Two costs are worth naming. An action set that depends on the policy layer in force means a
replay must pin that layer — but the index key already pins layer versions, so a policy
change re-derives rather than re-reading history. And an executor is now a component with
retries and a completion log, which is real code and was previously a handful of `if`
statements.

What deliberately does not change: nothing here gives a model the ability to act. A model
proposes; the engine derives; a layer licenses; an executor performs. Four steps, each of
which can refuse.

## Validation

- A pack that declares `merge` is rejected, naming the layer that must license it.
- An order containing `merge` and `close` is rejected as exclusive.
- Replaying a decision produces the same action set, byte-identical.
- Executing the same set twice performs each element once and reports the rest as skipped.
- A failed element reports its severity and leaves the others' records intact.

## Related Decisions

[ADR-0035](0035-the-verdict-reads-as-a-judgment.md) (the judgment this orders),
[ADR-0034](0034-preponderance-weighs-the-survivors.md) (a licence to act is a ground like
any other), [ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md) (the engine
stays pure), [ADR-0030](0030-ontology-layers-provenance-and-the-ratchet.md) (which layer may
hold which authority), [ADR-0018](0018-harness-invoked-verification.md) (actions as the last
step of a loop rather than a decision).

## Revision History

- 2026-12-15 — created, deriving actions as entailments with licences, exclusions and an
  executor outside the engine.
