# Roadmap: completing the reasoning system

**Status:** plan (2026-12-15). Companion to
[REASONING-SYSTEM.md](REASONING-SYSTEM.md), which is the target design; this is the order
in which it becomes real, and the evidence that each step produced.

**How to read it.** One critical path, because the dependencies are genuinely serial at the
start and fan out later. Every stage carries four things: what it is, the **example** that
flows through it, the **exit criterion** that says it worked, and the **risk it retires**. A
stage that retires no risk is not on the path.

## The ladder

Four maturity levels, and the word for each means something specific here.

| Level | It is | Judged by | It is not |
|---|---|---|---|
| **spike** | throwaway code answering one question | what we learned, written down | shippable, or kept |
| **proof of principle** | the mechanism works on controlled input | a fixture or a test that fails when the mechanism is removed | useful to a stranger |
| **proof of concept** | it works on our own real repository, end to end | a real pull request judged, a real page read | used daily |
| **MVP** | someone who is not its author uses it on real work | a person merges without reading the diff | finished |

## Dogfooding policy

The system will not gate the work that builds it until the capability being built exists to
gate with. Concretely:

- every stage's own pull request goes through the **current** gate, in this repository, as
  today — that does not change;
- a stage is only *judged* by the new machinery once the machinery has passed its own exit
  criterion, and then the dogfooding is one capability wide, not global;
- when a stage is dogfooded and the new gate complains about its own code, the finding is
  read as evidence about the gate before it is read as a defect in the code.

The reason is the one that applies to any bootstrap: a gate that blocks the changes that
would make it correct is a gate with a bug, and treating its verdict as authoritative hides
the bug. Partial dogfooding, one capability at a time, is the honest version.

## The critical path at a glance

```
 0 judgment document      spike   ─┐
 1 findings from facts    PoP     ─┤
 2 order as actions       PoP     ─┘
                                   │
 3 layers + validation    PoP     ─┐
 4 the index, one language PoC    ─┤
 5 rules over the index   PoC     ─┤
 6 hydration, incremental PoC     ─┘
                                   │
 7 credibility + authorities PoC  ─┐
 8 the inbox              PoC      ─┤
 9 retrieval as prior     PoC      ─┘
                                   │
10 tree + slice lifecycle MVP     ─┐
11 projection + surfaces  MVP     ─┤
12 calibration, auto-merge MVP    ─┘
```

Stages 3 and 4 can proceed in parallel with 1 and 2 if there are two people. Nothing else
overlaps, because each stage's example needs the previous stage's output to be legible.

---

## Stage 0 — the judgment document (spike)

**What.** Reshape `Decision` into the sections ADR-0035 defines, and render a pull-request
comment from them. No new engine, no new facts: today's gate output, re-shaped.

**Example.** One already-merged pull request from this repository, re-judged, its comment
rendered from `summary`, `findings`, `analysis` and `order` instead of from `reasons`.

**Exit.** A person who did not write the change reads only the comment and can say what was
decided, on which grounds, and what would change it. `credibility` may say `direct` only, and
`authorities` may say `none cited` — an empty section is allowed to be empty.

**Retires.** The risk that the document shape does not survive real data. This is the largest
unknown in the whole design, and it is the cheapest to test.

## Stage 1 — findings from the facts we already have (proof of principle)

**What.** Populate the sections from existing facts: the diff, the complexity measures, test
presence by convention. Introduce finding kinds (`hard`, `soft`, `richness`, `note`) and the
disposition policy.

**Example.** Two pull requests — one seeded defect, one ordinary change — producing different
finding sets from the same rules.

**Exit.** The seeded defect blocks with a `hard` finding naming its claim; the ordinary change
passes and its comment still carries at least one `note`. A test asserts that removing the
finding makes the verdict change.

**Retires.** The risk that findings and dispositions are one concept in disguise.

## Stage 2 — the order as actions (proof of principle)

**What.** Derive `comment`, `add_label` and `recommend_merge` as order elements with licences,
and execute them through the forge adapter with an idempotency key and a per-element record.

**Example.** The same pull request judged twice; the second run posts no second comment and
records `skipped: already done`.

**Exit.** Two runs produce one comment, and an element that would need a licence the pack does
not hold is refused rather than performed.

**Retires.** The risk that actions cannot be derived without the engine acquiring side effects.

## Stage 3 — layers with provenance and validation (proof of principle)

**What.** ADR-0030 in code: layers carry provenance and status, resolve in authority order,
and `problems()` becomes cross-layer.

**Example.** `adopt` on this repository writes a **proposed** layer for its conventions; a
person ratifies it; `problems()` reports a contradiction when a stated layer disagrees with a
sensed one.

**Exit.** A proposed layer changes no verdict; ratifying it does. A contradiction between two
committed layers is an error naming both.

**Retires.** The risk that the ratchet is a story rather than a state machine.

## Stage 4 — the index, one language (proof of concept)

**What.** Structure, imports and test facts at symbol level for the language this repository
is written in — the §4.5 families, plus census coverage.

**Example.** This repository: symbols, imports, test files, and an unparsed file deliberately
included so the census has something to report.

**Exit.** Two runs over the same tree produce byte-identical facts; the census names the
unparsed file; a symbol's span resolves to the right lines.

**Retires.** The risk that the index is either too coarse to answer anything or too fine to
afford.

## Stage 5 — rules over the index (proof of concept)

**What.** `untested change`, `blast radius`, `hollow test`, and the richness rules, over the
real index.

**Example.** A pull request that deletes a test while leaving the code it covered — the
`untested change` finding fires, and the covering test is found through an import edge rather
than a naming coincidence.

**Exit.** The finding cites the symbol, the test that used to reach it, and the claim it
supports. A repository with no tests at all produces `unproven` rather than `block`.

**Retires.** The risk that the rules are portable in theory and parochial in practice.

## Stage 6 — hydration, then incremental (proof of concept)

**What.** The keyed cache, full hydration, and incremental hydration scoped by reverse closure
— with the equality invariant asserted before it is trusted.

**Example.** Two commits on one branch: full hydration of the second, incremental from the
first, and the two states compared byte for byte.

**Exit.** `incremental(base, Δ) == full(new)` for that pair, and for a change that touches a
test only, and for one that touches nothing reachable.

**Retires.** The risk that incremental hydration is a wrong-pass generator.

## Stage 7 — credibility and authorities (proof of concept)

**What.** Evidence classes with declared weights, and authorities drawn from settled work
products with recency decay.

**Example.** A pull request that contradicts a settled decision on the same code path: the
contradiction is a finding, the authority is listed as `custom` with its age, and the
credibility section says why it was discounted.

**Exit.** A decision that cites a neighbour names it as an authority rather than as a reason;
a decision with no authorities renders "none cited".

**Retires.** The risk that similarity creeps back in as evidence without a class.

## Stage 8 — the inbox (proof of concept)

**What.** Questions become visible and answerable: `open → asked → answered | declined |
superseded | expired`, with cost and the person who declined.

**Example.** A changed endpoint with no visible auth check raises the question "is auth
enforced upstream?"; a person answers with a fact; the verdict changes from `unproven` to
`block` or `pass`.

**Exit.** Answering re-derives without a rebuild, the answer is a fact with a source, and a
declined question is visible as declined rather than missing.

**Retires.** The risk that the abduction loop cannot actually be driven by a person.

## Stage 9 — retrieval as a prior, never as a verdict (proof of concept)

**What.** `pgvector` retrieval over settled work products producing an `observed` rate with a
sample at index-build time, and the trap it must not fall into.

**Example.** Ten nearest settled cases, of which seven shared a verdict: the prior is recorded
with `k=10` and used to *order* questions, never to eliminate a hypothesis.

**Exit.** A rule that compares a similarity is rejected; a neighbour set containing the case
under judgement is rejected; a replay with the same key reproduces the neighbour set.

**Retires.** The risk that the statistical route quietly becomes the reasoning route.

## Stage 10 — the tree and the slice lifecycle (MVP)

**What.** The feature lifecycle from §12.4, visible: proposed, shaped, in hand, in review,
landed, measured, retired.

**Example.** This roadmap's own first slice, taken through every state, with its pass signal
evaluated on the merged result.

**Exit.** A person reads the tree and knows what is in hand and what is waiting, without
opening a pull request.

**Retires.** The risk that the OST is a diagram rather than a workflow.

## Stage 11 — the projection and the five surfaces (MVP)

**What.** Postgres projection of sections and findings; the review page, the inbox, the tree
browser, the ontology page, the policy page.

**Example.** An operator who does not read code ratifies a proposed layer and answers two
questions from the inbox.

**Exit.** Every row a page shows resolves to a document; the sync watermark is visible; a
stale projection says so.

**Retires.** The risk that the operator experience is a second-class rendering of a
developer's tool.

## Stage 12 — calibration and the first auto-merge (MVP)

**What.** Weights calibrated on merged pull requests and the seeded corpus, then auto-merge
licensed by a policy layer rather than a flag.

**Example.** Twenty consecutive merges with no human comment, one seeded defect caught, and
one false rejection that is then traced to a weight.

**Exit.** The three numbers that matter are measured and published: misses on the corpus,
false rejections on merged work, and attention per merge. A policy change re-derives verdicts
rather than editing history.

**Retires.** The risk that the system explains well and decides badly.

---

## What is deliberately not on the path

| Deferred | Why it can wait | What would pull it in |
|---|---|---|
| a second language in the index | one language proves the shape | a target repository that is not this one |
| constraint solving for test selection | greedy selection carries a small hypothesis set | large sets with expensive tests |
| aggregation inside recursion | staged outside the recursive term | fan-in over a closure, such as "most called symbol" |
| incremental matching with memories | re-derivation is fast enough at case scale | a cycle that exceeds the test loop's budget |
| retention and purge mechanics | nothing is deleted until there is something to delete | the first sensitive document |
| multi-project isolation | one project until the second arrives | the second project |

## What this plan assumes, and would be wrong about

Two estimates are guesses and are labelled as such. **The matcher is roughly a thousand lines
and the index maybe half that** — if either is three times larger, stages 4 and 5 absorb the
time and stage 12 slips by a month. And **the document shape is the cheap thing to change** —
if stage 0 shows the sections need to be different, everything after it shifts, which is
exactly why it is stage 0.

One assumption is load-bearing beyond its size: that a person will answer questions from an
inbox. If they will not, the abduction loop collapses back to what the sensors can see, and
the system becomes a linter with a good explanation — which would still be worth having, but
it would not be this architecture.

## Dogfooding, stage by stage

| Stage | Run through the current gate | Run through the new machinery |
|---|---|---|
| 0–2 | yes | no — the document is what is being tested |
| 3–6 | yes | from stage 5, `untested change` over this repository's own pull requests |
| 7–9 | yes | advisories only; nothing blocks on credibility or a prior |
| 10–12 | yes | the tree is used for its own remaining slices; auto-merge is licensed last |
