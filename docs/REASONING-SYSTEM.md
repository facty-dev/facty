# The reasoning system — architecture, domain model, schema

**Status:** target design (2026-12-15). Language- and dependency-agnostic: this
document names **roles**. [ADR-0027](adr/0027-datalog-facts-and-a-rete-shaped-orchestrator.md)
and [ADR-0028](adr/0028-engine-internals-one-matcher-three-modes.md) bind those
roles to decisions; which language implements them is a separate question and none
of the structure below depends on the answer.

**Companion reading:** [STACK.md](STACK.md) (the same system at stack granularity:
which choices are invariants, which are this ecosystem's picks), 
[ROADMAP-REASONING-SYSTEM.md](ROADMAP-REASONING-SYSTEM.md) (the
order in which this becomes real), [ONTOLOGY-LAYERS.md](ONTOLOGY-LAYERS.md) (why ontology is
layered), [ASSET-MODEL.md](ASSET-MODEL.md) (the artifact types),
[ADR-0024](adr/0024-a-judgement-is-claims-and-falsifiers.md) (how a judgement is
written), [ADR-0023](adr/0023-web-stack-laravel-rust-templates.md) (the dashboard).

## 1. What the system is

Evidence arrives as documents, diffs, repository trees and operator statements. A
sensor layer turns it into facts. A rule set derived from a signed ontology
computes what those facts entail. An orchestrator generates candidate
explanations, retires the falsified ones, and asks the cheapest question that
separates the survivors. The output is a decision document that names every rule
and fact it used, so it replays without a model and can be read by a person who
does not read code.

The system is a detective, not a compiler and not a chatbot: it does not produce
the answer, it produces the argument for an answer and the price of the next piece
of evidence.

```
                     ┌──────────────────────────────┐
  evidence ─────────▶│ sensors      deterministic   │──┐
  (files, diffs,     │   code, docs, repo, system   │  │  facts
   cases, trees)     └──────────────────────────────┘  │
                     ┌──────────────────────────────┐  │
  ambiguity ────────▶│ sensing      probabilistic   │──┤
  (messy documents)  │   one client, cached, ledger │  │
                     └──────────────────────────────┘  ▼
                                          ┌────────────────────────┐
                     rules (data, signed) │ matcher  forward       │
                     ontology (layered)   │          backward      │
                     ────────────────────▶│          closure       │
                                          └───────┬────────────────┘
                                                  │ entailments + derivations
                                          ┌───────▼────────────────┐
                                          │ orchestrator (abduction)│
                                          │ rank · prune · ask      │
                                          └───────┬────────────────┘
                                    decision.json │ (names its inputs)
                        ┌─────────────────────────┴──────────┐
                        ▼                                    ▼
              artifacts in git                     projection in Postgres
              (replay, audit)                      (operators, dashboards)
```

## 2. Four principles, each with a test

| Principle | The test that fails if it is violated |
|---|---|
| **Reasoning is first; storage serves it** | can the store be replaced without editing a rule? |
| **One matcher, two directions** | does a question ever ask for what forward evaluation cannot produce? |
| **Documents first, rows second** | does every row the dashboard shows have a document it came from? |
| **A judgement is claims and falsifiers** | can a claim that was never evaluated report as `unproven` rather than pass? |

Two more govern how components are chosen rather than how they behave:

- **Linkage by coupling times frequency** — per-activation work is in-process and
  direct; coarse or hazardous work crosses a process boundary, where the boundary
  is a feature.
- **Nothing in the verdict path calls a model** — the LLM senses and proposes; the
  engine decides.

## 3. The domain model

Nine things exist. Everything else is a view of these.

The domain term is **Pack**. The same artifact is still reachable under older
names — the CLI's `facty bundle sign|verify`, the `facty-bundle` crate, and the
`bundles/` directory — and ADRs written before this use "bundle" for it. The
domain model keeps one word so a reader is never left guessing whether two words
mean two artifacts; the implementation names are aligned when there is a reason
to touch them, not before.

| Entity | What it is | Identity | Lives in |
|---|---|---|---|
| **Pack** | the signed knowledge artifact: ontology + rules + fixtures + manifest | `id@version` plus signature fingerprint | `bundles/<name>/`, in git |
| **Ontology** | the layered statement of what is known: shape, conventions, priors, measures, exemptions, each layer carrying its provenance ([ADR-0030](adr/0030-ontology-layers-provenance-and-the-ratchet.md)) | content hash | inside a pack, resolved per case |
| **Rule** | `when → then`, with salience; data, not code | `id` unique within a pack | inside a pack |
| **Fact** | `subject, predicate, value`, plus either an observed `confidence` or a model `assertion` | `producer:kind:subject:predicate`, spelled out | case `facts.json`, index cache, Postgres |
| **Derivation** | one proof edge: `fact ← rule ← premises` | `hash(rule, sorted premises)`, 96 bits | decision trace, Postgres |
| **Hypothesis** | a candidate explanation, with a prior and its claims | `id` within a case | case `pack/hypotheses.json` |
| **Constraint** | an elimination or support rule aimed at one hypothesis | `id` within a case | case `pack/constraints.json` |
| **Question** | a missing fact that would discriminate, with a slot and its cost | `id` within a case | opened by the engine |
| **Decision** | the verdict, its reasons, checks, explanations, ranking and trace | `hash(inputs)`, 96 bits | `.facty/reviews/`, Postgres |

Identity is not one word. Every record above carries an `id` derived from its
identity tuple, a `label` allocated once and frozen so prose can cite it, and a
`title` and `description` written at creation. A description edit changes no id and
no label; a re-run of a producer returns the labels it already minted
([ADR-0032](adr/0032-identity-and-labels.md)).

Two more structures are compositions rather than entities:

- **Case** — a branch plus a directory: a pack, accumulated facts, opened
  questions, and the decisions reached. A case is a branch in git (ADR-0019).
- **Tree** — goal → opportunities → solutions → experiments. Intent, stated by a
  person, outliving any single case.
- **Action** and **execution record** — the elements of an order and what became of each.
  Both live and die with the decision that ordered them, which is why they are records
  rather than entities ([ADR-0036](adr/0036-an-order-is-a-list-of-actions.md)).
- **Turn** — one step of a session: what was asked, which operation ran, what it read and
  wrote, and what it cost. A turn is what makes a run replayable, and it is the record the
  `llm-calls` ledger and the harness log roll up into.

The relations that matter:

```
Pack ──contains──▶ Ontology, Rule
Pack ──loaded as──▶ Case ──accumulates──▶ Fact
Fact, Rule ──evaluated by──▶ Derivation ──supports──▶ Hypothesis
Constraint ──eliminates──▶ Hypothesis
Rule ──raises──▶ Hypothesis ──needs──▶ Question ──answered by──▶ Fact
Hypothesis, Derivation, Question ──summarised by──▶ Decision
Experiment ──passes when──▶ Decision(verdict)   (the tree's pass signal)
```

### 3.1 The hierarchy of authority

The artifacts are not peers. They sit in a hierarchy of norms, where a lower layer
derives its authority from a higher one and is void where it contradicts it. Naming the
levels buys the rules for free, because the legal vocabulary already solved amendment,
conflict and retroactivity.

| Layer | What it is | Who may make it | Amended by | On conflict |
|---|---|---|---|---|
| **constitution** | the goal, the standard of proof, who may decide, the domains served | a person, explicitly | a recorded decision, and it is the slowest thing here to change | a lower layer contradicting it is refused at load |
| **legislation** | a pack: its ontology, rules and fixtures | a person, and it is signed | a new version and a new signature | `lex superior`: higher wins, and the schema gate refuses |
| **regulation** | a repository's own recalled layers: conventions, measures, thresholds | a person editing the artifact, or a sensed layer once ratified | an edit and a commit | the more specific wins, and stated beats sensed |
| **policy** | exemptions, local weights, per-team choices | a person, with a scope and a source | an edit | it explains and never decides; an exemption with no scope explains nothing |
| **administrative act** | a decision on one case or one changeset | the engine | not amended — superseded by a later decision | it must give reasons, and it is reviewable |
| **precedent** | settled work products | a person settling them (a merge, a resolution) | never; superseded | persuasive only, and the weakest admitted class |

Six principles map onto machinery that already exists, which is the test of whether the
frame is load-bearing rather than decorative:

| Principle | Where it already lives |
|---|---|
| *entry into force* — a norm binds only once published | a sensed layer is `proposed` until a person ratifies it (ADR-0030) |
| *non-retroactivity* — a new norm does not change old acts | the index key pins the layer versions, so a new ontology is a new index, not a changed verdict for an old case |
| *ultra vires* — a lower act cannot exceed its delegation | `problems()` rejects a rule that uses a measure its layer did not declare |
| *lex superior* — the higher norm wins | a pack contradicting the goal is refused, and a policy cannot override legislation |
| *lex specialis* — the more specific governs among valid norms | stated beats sensed, and a repository layer beats a domain default (ADR-0030 §2) |
| *duty to give reasons* | the decision document, which is the product |

Two limits are worth stating rather than importing wholesale. **Precedent is not binding
here** where it is in common law: a settle can be wrong, and a corpus can be poisoned by
its own history, which is exactly why custom carries the weakest weight (ADR-0034) and why
the roads not taken are recorded beside the roads taken (§5.3). And **the constitution is
not unamendable**, only the slowest to change — an amendment is an ADR, so it is visible
and dated rather than inferred from a diff.

The practical gain is that a disagreement now has a level. "This exemption is wrong" is a
policy argument that needs a scope and a source. "This rule is wrong" is a legislative one
that needs a signature and a version. "This goal is wrong" is constitutional, and it is not
settled by an engine run.

### 3.2 The two lifecycles, and what each state permits

A slice's lifecycle is in §12.4 because it is what a person watches. Two artifacts have
lifecycles that govern what the system may do with them, so they belong here.

**A question is a gap in the evidence, and it moves through six states.**

```
            ┌──────────── declined (a person judged the cost above the value)
            │
open ──▶ asked ──▶ answered (a fact now fills the slot; the question records which)
            │
            ├──────── superseded (another answer made it moot)
            └──────── expired    (nobody answered inside the policy's window)
```

`open` means backward evaluation produced it; `asked` means it is in an inbox or assigned to
a sensor. Anyone may answer with a fact — a person, a sensor, or a model, and a model's answer
arrives as an assertion, never a confidence (ADR-0031). **Only a person may decline**, because
declining is a decision about spend rather than about truth, and it records the reason so a
later reader knows the gap was seen and priced. `expired` is recorded rather than deleted: a
question that nobody answered is information.

**A decision moves through four states, and an overrule is itself a decision.**

```
draft ──▶ final ──▶ superseded (a later decision on a later head replaces it)
             │
             └────▶ overruled  (a person disagreed, and the overrule says why)
```

`draft` is being computed and is not citable. `final` is written and immutable; from then on
it is quoted rather than edited, which is the promise in §12.3. `superseded` is ordinary
history: the old decision stays and keeps explaining itself. `overruled` is the interesting
one, and the design insists on one shape: **an overrule is a new decision of kind `overrule`
that names the old one and carries its own reasons, findings and order.** A person disagreeing
is a judgment too, so it goes through the same document rather than through a flag. The old
decision's status becomes `overruled` with a pointer, and both are readable.

That uniformity is the point: if an overrule were an exception, the audit trail would have a
hole exactly where someone was overridden.

## 4. The schemas

### 4.1 Artifacts: JSON, canonical, signed or hashed

A fact keeps absence honest: a field that is not there was not stated. It also keeps
numbers honest: a sensor counted, so it carries `confidence`; a model read something,
so it carries an `assertion` and no number at all, because a model's "0.9" has no
denominator we can name ([ADR-0031](adr/0031-numbers-name-their-reference-class.md)).

```json
{ "id": "codemetrics:complexity:crates/facty-gate/src/sense.rs#post:cyclomatic",
  "label": "sense.rs#post / cyclomatic", "type": "measure",
  "subject": "crates/facty-gate/src/sense.rs#post",
  "predicate": "cyclomatic", "value": 12,
  "confidence": 1.0, "source": "codemetrics 0.13.0",
  "title": "sense.rs post() scores 12 cyclomatic" }

{ "id": "model:reading:docs/contract.pdf#clause-4:party",
  "label": "clause 4 / party", "type": "reading",
  "subject": "docs/contract.pdf#clause-4", "predicate": "party",
  "value": "Acme Ltd",
  "assertion": { "direction": "supports", "strength": "moderate",
                 "span": "…signed by Acme Ltd…", "model": "…" },
  "title": "Clause 4 names Acme Ltd as a party",
  "description": "The signature block of clause 4 names Acme Ltd. This would be wrong if that block were a draft watermark." }
```

A rule is an atom list on each side, with variables marked, and no function
symbols — that is what makes closure terminate.

```json
{ "id": "r-complex-untested", "salience": 20, "schemaVersion": 2,
  "when": [ {"subject": "?f", "predicate": "cyclomatic", "op": "above", "measure": "cyclomatic"},
            {"subject": "?f", "predicate": "tested", "value": false} ],
  "then": [ {"subject": "?f", "predicate": "risk", "value": "high"} ] }
```

Variables join atoms, `op` compares, and `measure` resolves through the ontology's
`measures` table so a threshold is calibration rather than a constant. Negation is
stratified and checked at load. [ADR-0029](adr/0029-condition-vocabulary-atoms-operators-measures.md)
settles all three, and the same atoms are what make `closure` expressible.

A decision reads as a judgment: named sections, each answering a question a reader will
ask, and an order that says what follows from the conclusion
([ADR-0035](adr/0035-the-verdict-reads-as-a-judgment.md)).

```json
{ "label": "PR #51 · 2026-12-15", "verdict": "pass",
  "summary":   "Three files, two tests, one claim I could read. It holds; the risk claim
                about sense.rs was retired by a test in the diff.",
  "findings":  [ {"fact": "codemetrics:complexity:…:cyclomatic", "class": "direct"} ],
  "issues":    [ {"claim": "no untested change to the gate", "outcome": "held"} ],
  "analysis":  [ {"issue": 0, "rule": "r-untested-gate", "falsifier": "evaluated",
                  "result": "did not fire"} ],
  "credibility": [ {"source": "codemetrics 0.13.0", "class": "direct",
                    "corroborated": false} ],
  "authorities": [ {"work": "#48", "settled": "merged", "class": "custom",
                    "discount": "age"} ],
  "order":     [ {"verb": "comment", "target": "facty-dev/facty#51",
                  "reason": "the claim held", "licence": "pack:review-gate@1.2.0"},
                 {"verb": "recommend_merge", "target": "facty-dev/facty#51",
                  "reason": "no claim fired", "licence": "pack:review-gate@1.2.0"} ],
  "costs":     {"calls": 1, "tokens": 2841},
  "trace":     [ {"fact": "f-…", "rule": "r-…", "via": ["f-…"]} ],
  "indexKey": "sha256:…", "head": "…" }
```

A reader stops after `summary` and `order` and has the answer; one who reads `analysis` and
`credibility` has the argument, including why one source was believed over another. An
empty section says it is empty rather than going missing.

The order is a *list* of typed actions, each with its own reason and the layer that
licensed it, because a real order has several elements: comment, label, mark ready, close,
merge. Rules conclude those actions as entailments and an executor outside the engine
performs them, so the judgment cannot disagree with what the system does, and an
irreversible verb like merging is split into `recommend_merge` — always derivable — and
`merge`, which only a policy layer may license
([ADR-0036](adr/0036-an-order-is-a-list-of-actions.md)).

### 4.1.1 Every record explains itself

`title` and `description` are required on every record a person will read or a model
will later be given as context, because the moment of creation is the only moment
the context is known. A record that arrives without its own explanation forces the
next reader — human or model — to reconstruct it from identifiers.

| Record | `title` | `description` | Why it matters |
|---|---|---|---|
| Pack, ontology layer | required | required | an operator chooses between packs by reading them |
| Rule | required | required | a decision cites the rule; a sentence beats an id |
| Hypothesis, constraint, question | required | required | these are the sentences a person is asked to accept or answer |
| Decision | from the verdict | required | the summary a pull request comment carries |
| Sensed fact (model-read) | required | required | the next call reasons over it, so it must carry its own reading |
| Mechanical fact (sensor) | generated | optional | the triple is already a sentence: *sense.rs post() scores 12 cyclomatic* |

Two conditions keep this from becoming decoration. A `description` states what the
record asserts **and what would make it wrong**, never a restatement of the fields.
And it is written by whoever created the record, at creation, so it is a record of
what they knew rather than a later summary.

For models this is not cosmetic. A fact whose description names its evidence span is
cheaper and more accurate to reason over than one the next call has to reconstruct,
and a description that names its own falsifier is the input `unproven` needs to be
honest.

### 4.1.2 Time is data, never a clock read

Four rules, and they follow from determinism rather than from convenience:

- an artifact carries `at` when its producer knows the time — a decision, a run
  record, a sensed layer, a model call;
- the engine never reads a clock; a caller passes the time. That is what makes a
  replay byte-identical, and why `facty-engine` fails a test if it grows a clock;
- a mechanical fact carries no timestamp at all, so two runs over one tree produce
  the same bytes;
- the projection adds `created_at` and `updated_at` per row, which the framework's
  migration helpers supply in either language variant. A row timestamp describes the
  projection, never the artifact, and is excluded from anything hashed or signed.

### 4.1.3 The judgment document, as stage 0 built it

The ten sections are real: `crates/facty-gate/src/judgment.rs` derives them once,
when the verdict is formed, and the pull-request comment and the command line are
two renderings of the same `Section`s, so neither can compose prose of its own.
Seven differences from the shape above are deliberate, and this is where they are
recorded rather than absorbed.

| Here | As built | Why |
|---|---|---|
| `verdict: "pass"` | `verdict: "ready"` serialized; the document reads **Pass** | `facty:ready` is the label the forge adapter writes and CI keys on. The token changes with the policy layer that licenses verbs, not before it. |
| `costs: {calls, tokens}` | derived from `calls` and `tokens` | a review record written before the sections existed still reports what it cost |
| `findings[].class` | carried by `credibility` instead | an evidence class is a property of the source, not the fact; the classes arrive at stage 7 |
| `analysis: {issue, rule, falsifier, result}` | plus `evidence` | the count behind the result is what a reader checks |
| `order[].target`, `order[].idempotencyKey` | empty until `bind_target` names the pull request | the gate judges a changeset and does not know which forge asked |
| an exemption has no section | rendered inside `verdict`, saying it explains and does not decide | ADR-0035 has no section for it, and inventing one would make it look like a ground |
| three renderings | three: comment, CLI and the review page | the page derives a legacy record's presentation, never its verdict |
| `order` derived then performed | the executor is `facty-gate/src/order.rs`, reached through an `Actions` trait | the decision stays pure; the side effect lives at the edge, in `facty-cli/src/act.rs` |

**Layers (stage 3).** `Ontology.layers` holds `Layer`s with `provenance {from, source,
sensor, at, by}`, a `status` of `proposed | ratified | retired`, and `statements` whose every
field is optional: a layer that says nothing about the test tree leaves it alone. `resolved()`
is the one place the view is computed — base, then sensed, then stated, each sorted by name so
the order is total — and `decide` judges with that view, which is what makes "a proposed layer
changes no verdict" a property rather than a promise.

Two things came out differently from the plan. **Ratifying is one edit, not a rebuild**:
`facty ontology ratify` sets the status, records who, refuses to write a document `problems()`
would reject, and prints how many layers are in force. And **`problems()` validates the
resolved view, not the raw fields** — the first version read the document, which reported a
document whose conventions lived in a layer as empty, so ratifying anything was impossible.
That was the right failure to have early: it is the exact inconsistency ADR-0030 §6 warns
about, and validating one view is what closed it.

An `adopt` that produces a proposed layer is a real workflow change, and it is the one this
section predicted: `adopt` then `ratify`, with the second step a committed line naming a
person. `adopt --ratify <name>` does both for the person doing the adopting.

**Merging is licensed, not switched on (stage 12, first half).** `.facty/auto-merge.json` is a
policy artifact — `{enabled, licence, by}` — not a flag, and the default flipped with it: **no
policy file means no licence**, where the old switch was on unless a repository opted out. That
default was the bug: a repository that never read the docs was merged without asking. A file that
enumerates merging but names nobody is refused too, because a policy nobody stands behind is a
switch somebody forgot.

The licence flows where ADR-0036 §7 says it must. `order::Actions` gained `merge`; the policy
layer adds the `merge` element and licenses it; the executor checks the licence against the verb
before anything is performed, so a pack that concludes `merge` is refused and a policy-licensed
one is performed once, its record naming the layer. `gate-pr --merge` holds the pack plus the
policy, and the log shows which one allowed it.

**The slice lifecycle (stage 10).** `facty-store/src/phase.rs` derives a slice's phase from
the artifacts that exist — proposed, shaped, in hand, in review, landed, measured, retired —
so the only way to move a slice is to produce the artifact the next state means. The two gates
are enforced by construction: *in review* needs a decision whose `order` is not empty, because
a verdict that concludes nothing has not reached a reviewer, and *measured* needs the pass
signal read.

Two consequences worth naming. A merge is the one state no other artifact implies — a passing
review says the gate would merge, not that anybody did — so `Experiment.landed_at` records it,
written by the merge path, and a failure to write it is reported without pretending the merge
failed. And `abandoned` is the tree's word for a bet it closed, so it retires its slices.
`Story` answers the operator's question in one line: how many are in hand, waiting, settled.
`facty strategy tree` prints it above the tree, and the slice page leads with the phase.

**The inbox (stage 8).** A claim nobody evaluated is a question, and `facty-gate/src/questions.rs`
gives it a life: `open → asked → answered | declined | superseded | expired`. The question names
the claim, the registry's words for it, and the falsifier that would settle it — so the sentence a
person reads is the same sentence the analysis carries.

An answer is a fact (`settles(claim)`, source `answered by <who>`, confidence 1.0 because a person
said it), and `decide` reads it the way it reads a measurement: the unevaluated check becomes
evaluated, it fired or it held, and the detail names who settled it. No index is rebuilt and no
model is called, which is the difference between a loop somebody uses and one they abandon. A
decline is a state, not an empty field: it is on the page as declined, it produces no fact, and the
verdict stays `unproven` — the honest answer to "nobody checked".

`.facty/questions/` is the inbox, one file per question, and `facty inbox | answer | decline` are its
verbs. Re-judging a change does not throw away an answer somebody already gave.

**Credibility and authorities (stage 7).** Five classes from ADR-0034 — `direct`,
`corroborated`, `expert`, `custom`, `hearsay` — each with a declared weight. A weight
*orders survivors* and never eliminates one: `may_eliminate` is true for `direct` alone, and
that is the whole guard against a similarity score becoming a verdict.

Settled work reaches the gate as facts (`settled`, `verdict`, `touches`, `age_days`) from
`facty_store::review::settled_facts`, so a precedent arrives the same way a measurement does
and the gate still has no store and no clock. A precedent that touched a changed path becomes
an `authority`: class `custom`, its age stated, discounted when older than thirty days, and
named in the authorities section rather than folded into the reasoning. A prior *refusal* on a
changed path is a `soft` finding — `contradicts-settled` — because the earlier refusal may have
been about a different defect.

The credibility section now distinguishes its sources by class: the index is `direct` because
parsed structure is the thing itself; history is `custom`, and says so when discounted for age.
Weighing both as `direct` would be exactly the flattening the classes exist to prevent, and it
was the first thing this stage got wrong.

**Hydration and the key (stage 6).** `index::key` hashes the tree's paths and contents and
the *resolved* ontology — so two documents that judge the same way share an index — and the
parser's name, which is why a key change is a full rebuild by construction rather than a rule
someone has to remember. `Cache` holds one JSON file per key under `.facty/index`;
`hydrate` answers from it or builds and writes it back.

`incremental(root, base, changed)` re-reads the changed paths plus their **reverse closure**
over `imports`/`uses`, keeps every fact nothing could have touched, and drops the facts of a
file that is gone. The invariant is asserted over the whole index — paths, facts and census —
across five kinds of change. Writing it found the bug it was written to find: the redo list
re-added a deleted file, which turned a deletion into a phantom gap.

Measured on this repository: a full index is 1.2 s and a cached hydrate 0.12 s, byte for byte
identical. The cache is a cache: deleting it costs a rebuild and nothing else.

**Rules over the index (stage 5).** `facty-gate/src/rules.rs` reads the index's facts and
nothing else. Four rules, each with the claim it bears on in the registry:
*untested change* (a touched symbol no test reaches, or one whose test this patch deleted),
*blast radius* (a touched symbol with three or more importers), *no suite* and *partial
index* (both `richness`, both making the verdict `unproven` rather than blocking).

Two things decide whether they are honest, and both are structure rather than care. **Reach
is an import edge**, never a name that looks similar: a test reaches a symbol when it imports
the module or names the package. And **an absence claim is only made over a complete index**:
`files`, `parsed` and `unread` travel as census facts, and where a file could not be read the
richness finding stands in place of every conclusion the rules would otherwise draw.

The `diff` side of the join is line numbers: `touched_lines` reads a hunk header and gives
both numberings, because a symbol's span is post-patch and a deleted line is not in it.

`dispositions` makes these rules a repository's choice rather than the pack's fate: `soft`
defaults to a comment, and a repository that wants untested changes withheld states
`{"soft": "withhold"}` in its ontology.

**The page (stage 0's third rendering).** `crates/facty-serve` reads the same
`Decision::sections()` the comment and the CLI render, so all three now show one document.
Two things are the page's own and no more: the question each section answers (carried on
`Section` from ADR-0035 §1, so a comment can keep ignoring it) and the record of what a run
did about the order — `order.jsonl` beside the review, shown separately from section 8
because "the order recommends a merge" and "a comment was posted" are different claims.

A record written before the sections existed still opens as a document: `derive_sections`
fills the presentation and restores the recorded verdict, reasons and summary byte for byte,
so a page may present a decision it did not make and may not re-decide one.

**The executor (stage 2).** `order::execute` takes the action set, the layers in force, an
`Actions` implementor, a completion log and the body a comment speaks, and returns one
record per element. It checks the licence against the *verb* before it touches anything, so
a pack that concludes `merge` is refused rather than obeyed; it refuses an element with no
idempotency key, because an action that cannot be repeated safely must not be repeated; and
a failure carries a severity without retracting the other elements.

The log is `order.jsonl` beside the review record, one line per element, keyed by
`idempotencyKey`. That is what makes two CI runs over one head post one comment: the second
run reads the log and reports `already done`. It is a log rather than a forge query on
purpose — the executor's memory is a file it owns, and asking GitHub whether it has seen a
body before would make idempotency depend on an API's paging.

Two things the ADR declares are still only declared: **exclusions** (`merge` ⊕ `close`,
`mark_draft` ⊕ `mark_ready`) are not yet checked, because no verb that could conflict is
derived until a policy licenses a merge; and `merge` itself stays outside the executor, in
`gate-pr --merge` behind `.facty/auto-merge.json`, until stage 12 turns that file into a
policy layer.

Two things about `analysis` were learned by reading a real verdict, and they are
the reason stage 0 exists. It must name the condition, not the failure — *Tests
have real assertions — 0 assertion call(s)*, never *The tests assert nothing —
held*, which contradicts itself. And it must not repeat the outcome the `issues`
column already carries: the evidence and the falsifier are the reasoning, the
verdict word is not.

### 4.2 Relational: Postgres is the operator's view

One rule governs the whole schema: **documents are written first, rows are
projected, and a row that has no document is a bug.** The projection carries an
`index_key` and a `source_digest` on every derived row so a screen can say how
stale it is.

| Table | Purpose | Native features that earn their keep |
|---|---|---|
| `tree_nodes` | goal / opportunity / solution / experiment | `ltree` path, so "everything under this problem" is one `<@` |
| `judgement_frames` | one row per claim, slots per falsifier | `hstore` slots + GIN, so a new slot is not a migration |
| `facts` | the index, queryable | `(subject, predicate)` btree, GIN on predicate, typed value columns |
| `rules` | the rule AST | `jsonb` + GIN, so "which rules mention predicate X" is containment |
| `derivations` | `fact, rule, via text[]` | GIN on `via`, so corroboration is one query |
| `hypotheses`, `questions` | live abductive state | plain columns; slots are data |
| `decisions` | verdicts, with `index_key` and `head` | `jsonb` for the sections, so a page renders one without re-reading the artifact |
| `sensors` | which analyser produced which numbers | `(name, version)`, keyed into `facts.source` |
| `index_keys` | one row per built index: key, counts, census | the census makes "measured and clean" distinguishable from "not measured" |

Recursive CTEs are the explainability device: a closure query over `facts` and
`derivations` reads as a proof, and a reviewer can follow it without running the
engine. The database computes *views* of reasoning; it never computes the verdict.

### 4.3 Retrieval, which is sensing rather than reasoning

Three native features do the work, and none of them computes a verdict
([ADR-0033](adr/0033-retrieval-is-evidence-not-confidence.md)):

```sql
create table spans (                    -- what a sensor or a model actually read
  id       text primary key,            -- sha256 of the normalised text
  source   text not null,               -- "docs/contract.pdf#clause-4"
  text     text not null,
  embedder text,                        -- "mistral-embed-2026-11", null until embedded
  vector   vector(1024)
);
create index spans_hnsw on spans using hnsw (vector vector_cosine_ops);
create index spans_tsv  on spans using gin (to_tsvector('english', text));
create index spans_trgm on spans using gin (text gin_trgm_ops);

create table retrievals (               -- one row per pass, pinned by the index key
  index_key text not null,
  purpose   text not null,              -- prior | context | dedup
  query     text not null,
  method    text not null,              -- knn | ts_rank | trigram
  k         integer not null,
  floor     real,
  hits      jsonb not null              -- [{span, score, outcome?}]
);
```

The division of labour is the point. kNN runs during the build and turns settled
outcomes into observed facts with a sample; lexical ranking and trigrams find and
collapse spans before anything is counted; the engine only ever reads what the build
wrote. A similarity is stored as provenance and never compared by a rule, and the case
under judgement is excluded from its own neighbour set, so an argument cannot cite
itself.

### 4.4 The substrate tables

The dashboard's migrations already own users, sessions, cache, jobs, the intent tree
and judgement frames. The substrate adds six tables: `spans` and `retrievals` in
§4.3, and the four below. Specifying them here keeps the shape from being invented
twice:

```sql
create table index_keys (
  key           text primary key,        -- sha256(tree ⊕ ontology ⊕ rules ⊕ pack ids)
  built_at      timestamptz not null,
  fact_count    integer not null,
  closure_count integer not null,
  census        jsonb not null           -- what was measured, by which sensor version
);

create table facts (
  index_key  text not null references index_keys(key) on delete cascade,
  id         text not null,              -- "codemetrics:complexity:<path>#<sym>:cyclomatic"
  label      text not null,              -- the handle a person cites
  subject    text not null,              -- "crates/facty-gate/src/sense.rs#post"
  predicate  text not null,              -- "cyclomatic"
  val_str    text,                       -- exactly one of the three is set,
  val_bool   boolean,                    -- which is how absence stays absent
  val_num    double precision,
  confidence real not null,
  source     text not null,              -- "codemetrics 0.13.0"
  title      text not null,              -- written at creation, not reconstructed
  description text,                      -- required for sensed facts, optional here
  primary key (index_key, id),
  check (num_nonnulls(val_str, val_bool, val_num) <= 1)
);
create index facts_lookup on facts (index_key, subject, predicate);
create index facts_predicate on facts (index_key, predicate);

create table rules (
  pack_id  text not null,
  rule_id  text not null,
  version  integer not null,             -- schemaVersion, so v1 and v2 both load
  salience integer not null default 0,
  ast      jsonb not null,               -- atoms; GIN makes containment a query
  primary key (pack_id, rule_id)
);
create index rules_ast on rules using gin (ast jsonb_path_ops);

create table derivations (
  index_key text not null,
  fact_id   text not null,
  rule_id   text not null,
  via       text[] not null default '{}', -- the premises, in canonical order
  depth     integer not null,
  primary key (index_key, fact_id, rule_id, via)
);
create index derivations_via on derivations using gin (via);
```

Every table above also carries `created_at` and `updated_at`, which the migration
helper supplies; they describe the projection and are excluded from anything hashed
or signed. A rule's `title` and `description` live inside the `ast` jsonb and are
enforced by validation rather than by a column.

Two details carry invariants rather than convenience. The `check` on `facts` is the
relational form of "a field that is absent is a field nobody stated": a value is one
of three shapes or none, never two. And the primary key on `derivations` includes
`via`, so two proofs of one fact coexist instead of the first one winning, which is
what makes corroboration a query.

### 4.5 The code index, and the discipline that keeps it useful

Richer rules are authoring work now: the vocabulary has operators, variables across atoms and
closure (§4.1, ADR-0029), so a rule can already say what it needs to say. What limits the
system is the facts. Sensors emit per-symbol measurements today — `path#symbol` subjects with
`cyclomatic` and `debt` — which is enough for a ratchet and nowhere near enough for a review
gate that has to answer "is this tested", "what depends on this" or "does this follow the
conventions".

The discipline that keeps the index from becoming an expensive hobby: **a fact family exists
because a rule reads it.** Every family below names its consumer, and a family with no
consumer is not built.

| Family | Example predicates | Cost to produce | What it enables |
|---|---|---|---|
| **structure** | `defines(path, sym)`, `kind(sym, fn)`, `span(sym, …)`, `package(path)` | tree-sitter, deterministic | every other family addresses symbols through this one |
| **measures** | `cyclomatic(sym, n)`, `cognitive(sym, n)`, `debt(sym, n)` | existing analysers | thresholds, the ratchet, "where is the risk concentrated" |
| **imports** | `imports(path, path)`, `uses(path, package)` | same parse | layering violations, cycle detection, blast radius |
| **tests** | `test(path)`, `asserts(sym, n)`, `exercises(test, sym)` | parse plus naming, later a call graph | "is this change tested", hollow-test detection |
| **change** | `touched(commit, path)`, `author(commit, who)`, `reviews(pr, who)` | git plumbing | ownership, churn, "who knows this" |
| **conventions** | `naming(sym, snake)`, `layer(path, domain)` | ontology plus parse | style claims that a person can read |

**Recursion is where the index pays.** `imports` transitive, `callers` transitive and
`exercises` folded over calls are closures, and they are the questions a reviewer actually
asks: what reaches this, and what reaches it. This is the workload `closure` exists for.

**Scale decides which step of ADR-0028 is taken.** A mid-sized repository is around 10⁴
files and 10⁵ symbols, with edges of the same order — enough that a naive pass is seconds
and a closure is where a naive pass stops being acceptable. The ladder is already written:
predicate indexes first, semi-naive deltas in `closure` second, memories never unless a
measurement demands them.

**The index has to say what it could not read.** A file that fails to parse produces no
symbols, and from that silence a rule would conclude "nothing untested here". So the census
carries per-family coverage, and an unparsed file is a recorded gap rather than an absence —
the same rule the sensor census already follows at smaller scale.

**As built (stage 4).** `facty-gate/src/index.rs` produces the structure, imports and
test families for Rust with `syn`, and `facty index <dir>` runs it. On this repository:
134 files, all parsed, 7,104 facts, 1.2 s, byte-identical across two runs.

Three things the writing found that the design did not say:

- **A statement macro is not an expression macro.** `assert!(x);` parses as `Stmt::Macro`
  and reaches `visit_stmt_macro`; counting only expressions found zero assertions in every
  test in the repository. A count of zero is indistinguishable from "no test asserts", which
  is exactly the wrong answer to be wrong about.
- **One fact per id.** The store's primary key is `(index_key, id)`, and two `use super::…`
  lines in one file produced the same id twice. A second proof of one fact belongs in
  `derivations`; the index deduplicates.
- **`use crate::A::B;` often names an item, not a file.** 76 of this repository's imports
  resolve to no file and are recorded as `unresolved_import` and counted in the census rather
  than pointed at `src/lib.rs`, which would make every file look like it depends on the crate
  root. What resolves is enough for the edge stage 5 needs: a test that names the package it
  exercises.

The census carries `files`, `parsed`, `unread` (with a reason per gap) and
`unresolved_imports`, and `Index::complete()` is the predicate a rule checks before making an
absence claim.

**Four things deliberately not indexed.** Type information, because it is a compiler's job
and a partial one misleads. Control flow within a function, because the measures summarise
what the rules ask about. Embeddings of code, because retrieval covers that where it is
needed and a vector column of source is a maintenance cost with no rule behind it. And
anything the target language's own tooling reports better — `go vet`, `clippy` — because the
index is a substrate for reasoning, not a replacement for a linter.

### 4.6 The base pack ships rules, and a project extends the model

A pack that only described a repository's shape would leave every rule to be written per
project, which makes the factory a framework. The base pack carries rules, and they are
the reason the fact families in §4.5 exist:

| Base rule | Reads | Says | Its falsifier |
|---|---|---|---|
| untested change | `touched`, `exercises` | a changed symbol no test reaches is a risk claim | a test that reaches it appears in the diff |
| hollow test | `asserts` | a test with no assertion does not test | the test asserts something |
| blast radius | `imports*`, `callers*` | a change to a widely reachable symbol needs wider review | nothing reaches it |
| layering | `imports`, `layer` | an import against the declared direction breaks a convention | the layer allows it |
| cycle | `imports*` | a cycle is a finding | the parser shows no cycle |
| risk concentration | measures, `touched` | churn times complexity ranks where attention goes | the symbol is stable and simple |
| ownership gap | `touched`, owner | a change in an unowned area asks for an owner | an owner is declared |
| convention drift | `naming`, `layer` | new code that breaks a stated convention is fixed or explained | the ontology exempts it |

Each rule carries a falsifier, because a rule without one is an opinion with a rule's
shape.

**A new project extends the model by declaring types, not by changing code.** A pack layer
may add entity types and relationships:

```json
{ "entities": [ { "name": "adr", "identity": "path",
                  "fields": {"number": "integer", "status": "string", "date": "date"} } ],
  "relationships": [ { "name": "supersedes", "from": "adr", "to": "adr" },
                     { "name": "governs", "from": "adr", "to": "path" } ],
  "consumedBy": ["r-superseded-adr", "r-ungoverned-path"] }
```

**The test for whether it needs engine support** is a single question: is the extension
expressible as facts and predicates? A new entity type, a relationship, a field and a
validation are all facts, so they need no engine change — only a sensor to produce them and
a projection to display them. What would need machinery is aggregation or quantification
inside a rule ("no more than three callers", "for every caller"), and that is on the deferred
list rather than smuggled in.

**Sensing can propose the extension, and only a person ratifies it.** A repository's own
conventions imply its types: a directory of numbered documents implies `adr` with
`supersedes`; `docker-compose.yml` implies `service` with `depends_on`; `dbt_project.yml`
implies `model` and `dataset` with lineage; `CODEOWNERS` implies `owner`; `Cargo.toml` or
`pyproject.toml` implies `package`. `adopt` can detect those and write a **proposed** layer
(ADR-0030), which is where the answer to "I am not sure what those things are yet" lives: the
mechanism does not require knowing them in advance, because the repository names most of them
and a person names the rest.

**Two disciplines keep this from sprawling.** No rule, no type — the same rule as §4.5, so a
type exists because something reads it. And every type needs three things before it is real:
a sensor that produces it, a rule that consumes it, and a projection that shows it. A type
with two of the three is a draft.

### 4.7 Richness rules: whether the evidence can carry a claim at all

The rules in §4.6 judge a change. These judge the *measurement* — and they are the most
portable rules in the pack, because they speak only in counts and ratios over the fact
families, never in syntax. Every fact they read exists for any language whose parser we
have, which is the whole set we claim to support.

The principle they enforce: **a rule that concludes from absence must first check that the
index could see what it is missing.** Silence is not innocence, and a suite that never
asserted is not a suite.

| Rule | Reads | Says | Consequence |
|---|---|---|---|
| **partial index** | census coverage | fewer than the required share of files parsed | absence claims are `unproven`, not satisfied |
| **no suite** | `test`, `asserts` | no test file parsed at all | "tested" is `unproven` for every change: not false, unknown |
| **thin suite** | `asserts`, `test` | assertions per test below the declared floor | "the tests pass" is weak evidence, and the credibility section says so |
| **narrow suite** | `exercises` | tests exist but reach few modules | passing tests say little about the parts they do not reach |
| **reachless test** | `exercises*` | a test reaches no production symbol | it is a placeholder, and a change "covered" by it is untested |
| **measure-blind** | measure families | no measure exists for the symbols in question | a risk claim may not rest on complexity; it must say it has none |
| **stale measure** | `source`, index key | the measure predates the change | the number is discounted by age, like any precedent |

Two of these are load-bearing in a way the others are not. **Partial index** is the guard
against the single most dangerous inference in the system — concluding "nothing untested
here" from a file the parser skipped — and it belongs at the top of the pack because every
other absence claim inherits it. **No suite** distinguishes a repository that fails a test
from one that has none, which is the difference between `block` and `unproven`.

They also give the evidence classes somewhere to descend from. A claim resting on a thin
suite is still `direct` evidence in kind, but it is weak in weight, and the credibility
section says which of the two it was. That is the difference between an honest verdict and a
confident one.

Because these rules decide whether other rules may fire, they run first, and their outcome is
a fact like any other — `usable(exercises, weak, reason)` — so a later rule can be conditioned
on it rather than being written twice.

### 4.8 Findings and dispositions are separate, because the goal is merging

The product's goal is auto-merging, and the way it is measured is already written down:
gate misses on the seeded-defect corpus, false rejections on merged pull requests, and human
attention per merged pull request. A rule set that grows to block more moves the second of
those the wrong way, so the design must not let a rule decide its own consequence.

**A rule establishes a finding. A policy decides the disposition.** That separation is what
makes adding a rule an act of understanding rather than an act of caution.

| Finding kind | Example | Default disposition | Changed by |
|---|---|---|---|
| **hard** | a falsifier on a stated invariant fired | withhold, and name the remedy | nothing — this is the one that must hold |
| **soft** | a risk observation with no invariant behind it | comment, and lower the weight in the ranking | policy, per repository |
| **richness** | the evidence could not carry the claim | ask for what is missing (`unproven`), not a refusal | policy, per repository |
| **note** | something a reviewer would want to know | rendered in `analysis`, no order at all | — |

The richness rules in §4.7 are mostly `richness` findings, not blockers. A repository with a
thin suite does not fail every pull request; it says "I could not establish tested, here is
what would let me", which is the honest position and the one that keeps the gate out of the
way of work it simply cannot see.

**Notes are the point of "understanding is required".** The judgment has sections for a
reason: a passing verdict should still explain the shape of the change — where complexity
concentrates, what the blast radius is, which conventions it kept. A `note` finding costs a
reader nothing and tells them something, and it is how the system stays useful when it is
agreeing.

**Every rule declares two things and is deleted if it lies about them:** the finding kind it
produces, and the direction it moves the merge decision. Calibration is per rule, against
merged pull requests for false rejections and the seeded-defect corpus for misses, so a rule
that improves neither is removed rather than kept as insurance. A `note` that nobody reads is
the same as a rule that never fires.

This is the guard against overfitting: the question is never "what else could we block", it is
"what does this catch that a person would have caught, and what does it wrongly stop".

**As built (stage 1).** Two things here became code rather than prose, and one became
less than planned.

`Finding.kind` is one of `hard`, `soft`, `richness`, `note`, and `verdict_of` is the whole
of the table above in one function: a `hard` finding blocks by itself, a `richness` one
makes the verdict `unproven` unless something worse holds, and a `soft` or a `note` changes
nothing about whether the change may merge. The verdict is no longer an argument a caller
passes — the gate used to be told `"blocked"` and now derives it, which is what makes the
test "remove the finding and the verdict changes" meaningful rather than circular.

The policy is a field on the ontology (`dispositions`, a map from kind to `withhold`,
`ask`, `comment` or `nothing`), so a repository states its own risk appetite and
`problems()` rejects a kind or a disposition nobody has heard of. `hard` cannot be moved:
a falsified invariant is not an appetite, and `DispositionPolicy::disposition` returns
`withhold` for it before it consults anything. That is the one hard-coded row, and it is
deliberate.

What was planned and is not here: findings drawn from the **complexity measures**. They
are real (`Pmat::complexity_facts`), but nothing in the gate's path runs the analyzer, and
`decide` must not start one — a verdict that spawns a process is a verdict that depends on
the machine. The seam exists instead: `decide` takes the facts a caller sensed elsewhere,
and stage 4's index is the caller that has some. Filling the seam with no caller would have
been a parameter nobody uses.

### 4.9 Rules about the tree: the intent is an artifact, so coherence is checkable

Because the OST lives in the ontology rather than in a slide deck, the relations between its
nodes are facts, and the rules over them are language-agnostic in the strongest sense: they
read the tree, the spec, the diff and the tests, and nothing about syntax at all.

That makes them useful in two places the gate cannot reach. During development they run
beside linting, typechecking and the high-level test, where a finding costs a minute rather
than a review cycle. And at review they confirm the change still means what its slice says.
`facty run` already has one of these — *a change touching neither the ontology's source nor
its tests is not ready* — and the rest are the same shape.

| Rule | Reads | Says | Finding |
|---|---|---|---|
| **anchored** | tree | a slice names a bet, the bet names a problem, the problem is reachable from the goal | hard — an unanchored slice has no outcome to serve |
| **problem exists** | tree | a solution names a problem that exists | hard — the tree's own invariant |
| **surface** | spec, diff | the diff stays inside the surface the spec declared | soft, or hard where the spec is signed |
| **bears on its signal** | slice | the pass signal is something this change can affect | soft — a slice its own change cannot test |
| **scope** | slice, diff | the change is one slice's worth, not a solution's | soft — the split was wrong, which is worth knowing |
| **test names the slice** | tests, tree | a golden-journey test exists that names this experiment | richness — a claim with no test |
| **no orphans** | tree | no dangling experiment, no unattached solution after the change | hard |
| **evidence sits with the problem** | tree | the bet's evidence is about the problem, not the slice | note |

The `surface` rule is the general form of the check the gate already makes between a pull
request's description and its diff, with the slice's spec standing in for the description and
the tree giving it a reason to be believed.

**Anchored is the one that keeps the rest honest.** If a slice cannot be walked up to the
goal, then every rule below it is judging work that has no stated purpose, and the analysis
section would be explaining a change nobody asked for. That is a hard finding because it is
the failure the whole apparatus exists to prevent, and it is cheap: it reads one artifact.

**Two of these are deliberately soft.** Scope and bearing are judgements about how work was
cut, and the person who cut it may have had a reason the tree does not record. A soft finding
says so, the analysis section carries the reasoning, and the disposition policy decides
whether it warrants a comment.

## 5. The engine

One matcher, three modes, one semantics:

```rust
trait Matcher {                       // names are roles; the interface is the contract
    fn assert(&mut self, facts: &[Atom]) -> Result<()>;
    fn retract(&mut self, facts: &[Atom]) -> Result<()>;
    fn forward(&mut self, budget: Budget) -> Result<Vec<Activation>>;   // discovery
    fn backward(&self, goal: &Atom) -> Result<Vec<Gap>>;                // grounding
    fn closure(&mut self, relation: &Predicate) -> Result<Vec<Atom>>;   // recursion
    fn derivations(&self) -> &[Derivation];
}
```

Two indexes are built from one rule AST at load: forward, keyed by predicate
appearing in a `when`; backward, keyed by predicate concluded in a `then`. The
orchestrator drives; it is neither forward-first nor backward-first.

The abduction cycle, which is the whole of the orchestrator:

```
1 propose    forward: which hypotheses do the current facts raise?
2 prune      guard: which are eliminated by a constraint that matched?
3 ground     backward: for each survivor, what is missing that would settle it?
4 select     which cheapest set of questions separates the survivors?
5 ask        a person, a sensor, or a model fills a slot
6 repeat     the answers are asserted; return to 1 until no question is worth its cost
7 verdict    survivors, ranked, with the derivation that put each one there
```

Every cycle appends derivations, so the trace is the history of the loop rather
than a reconstruction after it, and `why` is a backward walk computed on demand.

**Naive first.** No memories, no delta propagation, re-derivation per turn. If a
measurement demands more, the order is predicate indexes, then semi-naive deltas
in `closure`, then memories with retraction. The interface never changes, so a
strategy change is never an interface change (ADR-0028).

### 5.1 Three grades of justification, and what each may do

A verdict does not have one kind of support. It has three, they arrive from different
places, and only one of them is allowed to retire a hypothesis.

| Grade | Comes from | Exists on day one | May eliminate | May order |
|---|---|---|---|---|
| **deduced** | an ontology rule plus facts, with a falsifier that was evaluated | yes | **yes** | yes, by survival |
| **measured** | a rate with a sample, from settled outcomes or a labelled corpus | only if a synthetic corpus is built | no | yes |
| **stated** | a person's judgement, labelled as theirs | yes | no | yes, and says so |

**Only a fired falsifier eliminates.** A number never retires a hypothesis — not a
similarity, not a prior, not a score below a threshold. It may reorder the questions
worth asking, which is a much smaller power and the one that history is actually good
at.

**Cold start is the normal case.** A new domain has no settled outcomes on the day it
is deployed, and the design must not quietly degrade there. It does not: a pack whose
rules carry falsifiers can eliminate categorically, so a verdict reached with no
history at all is still a verdict, and the decision says which grade carried it. What
the absence of history costs is ordering — which question to ask first — and the
system reports that rather than inventing a confidence to cover it.

**A synthetic corpus is a legitimate way to bootstrap a rate**, and the seeded-defect
corpus and `calibrate-prs` already exist for it. A rate measured that way names its
source as synthetic, carries its sample, and is not mistaken for production evidence.
That is the honest middle path between "no numbers" and "made-up numbers".

**Ontology text is queryable, and that is what retrieval is for at bootstrap.** With
`title` and `description` on every layer, rule, hypothesis and span (§4.1.1), a new case
can be attached to stated knowledge before any outcome exists: which rules mention this
subject, which prior cases' descriptions resemble this clause, which hypothesis a
person already wrote down. Retrieval supplies candidates; deduction decides them. No
history is required for either half.

### 5.2 History is not a criterion

What happened before is evidence of a ranked kind rather than the criterion itself, and
the ranking is what decides how much it may move a verdict.

| Use | The statement it produces | Kind |
|---|---|---|
| **ordering** | this question is cheaper or more informative first | a cost, not a truth |
| **contradiction** | this decision conflicts with a settled one at `<ref>` | a fact about two records |
| **calibration** | a rate with a sample, measured from settled work products | measured, with a denominator |

**Resemblance is the weakest admitted ground, and never a sufficient one.** Analogy to
past work is evidence in every practice that uses it — weak, rebuttable and ageing — so a
verdict may weigh it as *custom*, with a declared decay. What it may never do is retire a
hypothesis or establish one alone. The criterion stays the semantic validity of the work
product: whether each claim maps to evidence that can be checked and each falsifier was
actually evaluated ([ADR-0034](adr/0034-preponderance-weighs-the-survivors.md)).

**Two operations, not one.** Falsification *removes* a hypothesis; preponderance *selects*
among the ones left. Removal needs a fired falsifier and nothing else. Selection needs a
standard, and the standard here is preponderance — a merge gate asks whether a change is
more likely safe than not, which is the civil measure and not proof beyond doubt. The
verdict states the classes it weighed, the arithmetic, and whether it cleared the bar, so
a reader can argue with a weight instead of a number that appeared from nowhere.

| Class | It is | May establish | May remove | May tip |
|---|---|---|---|---|
| direct | a measurement by a named analyser, or a span retrievable in the artifact | yes | no | yes |
| corroborated | direct, confirmed by an independent source after deduplication | yes, more | no | yes |
| expert | a model's reading, with the span it read | yes, less than direct | no | yes |
| custom | similarity to settled work, with recency decay | no, alone | no | yes |
| hearsay | a summary of a source not in the record | no | no | no, it prompts a question |

**Contradiction is the sharpest of the three and the first worth building.** *This
decision says the change is safe; the settled decision on `#48` says the same code path
is untested* is a fact about two records, and it is what a corpus of work products is
actually for. Similarity gets you to the pair; the conflict is what gets reported.

**Settledness is earned, never assumed.** A merged pull request is settled by the merge,
a review comment when its thread resolved, a decision when it was reached. Each historical
record carries an `outcome` and who settled it, and an unsettled one may inform retrieval
and may never label a neighbour.

**The unit is the work product, not the case.** A case is a branch; the things worth
comparing are the diff, the comment and the decision — many per case, each with its own
outcome. The index is built over work products, and §4.3's spans are extracted from them.

### 5.3 The tree is the same machinery, one level up

The triple diamond's second half is convergence, and convergence is a selection among
survivors. Read the intent tree through the operations this document already defines and
it is not a separate system:

| Diamond | Divergence | Convergence | The operation |
|---|---|---|---|
| discovery | problems, opportunities | which ones to pursue | preponderance over stated and measured evidence |
| definition | solutions, bets | the bet | a claim with a pass signal that could fail |
| delivery | candidate slices | which slices now | ordering by cost and information gained |

An experiment is a falsifier for a bet. A slice is the cheapest test that separates the
surviving bets. The pass signal is the decision a test produced — which is why it is
measured on a verdict rather than asserted in prose. And prioritisation orders the queue
and never decides the question, in exactly the sense of §5.1: a WSJF score says what to
work on next, and the experiment says whether it was right.

Two existing facts already encode the hierarchy. `goal-create` and `opportunity-create`
are the only operations the model may not call, because intent enters from a person: the
top of the thesis is *stated*, and what hangs below it is tested. And a problem with no
evidence attached reads `unproven` on every surface, which is the same rule as ADR-0024,
applied to a claim about a market instead of a claim about a diff.

**Three things this needs before the analogy is sound.**

*A failed experiment falsifies a bet only if the bet predicted the failure.* A bet recorded
as "this will work" is falsified by a failed slice; one recorded as "this is worth trying"
cannot be falsified at all and reads `unproven` forever. The pass signal has to be a
statement that could fail, which is a requirement on the tree's artifact rather than on
the engine.

*Slices of one bet are not independent corroboration.* They share the ontology's
assumptions, so three successes are one assumption tested three ways, not three sources
agreeing. Deduplication at this level is by assumption overlap, not text similarity — the
corroboration rule from ADR-0034 applied honestly, where the temptation to double-count is
strongest.

*The tree must record the roads not taken.* Priority ordering funds a node, and funding a
node raises its evidence, so a tree that remembers only what it pursued will read its own
choices back as confirmation. An abandoned branch with a reason, committed next to the one
that survived, is what keeps the thesis from eating its tail.

## 6. The index and its lifecycle

The index is a **cache**, never a store:

```
key = sha256( tree ⊕ ontology ⊕ rules ⊕ pack identities )

build(key):   sensors + artifacts + git metadata ──▶ facts
              facts + rules ──▶ entailments + derivations
              write a census fact: what was measured, by which sensor version

read(key):    memory (session) → disk (.facty/index/<key>/) → rebuild
write:        disk, plus the Postgres projection for operators
invalidate:   the key changes, or nothing
```

Retrieval happens here rather than in the matcher: a kNN pass over settled outcomes
becomes an observed fact during the build, which is why the engine needs no database
connection and a replay re-runs nothing.

The key is coarse on purpose. Tracking which row invalidates which entailment is
the version of this that produces a stale verdict without saying so; a rebuild
costs seconds and a wrong verdict costs trust.

The **census fact** is load-bearing at scale. A missing relation must read as "not
measured", never as "absent", or the engine will reason confidently from silence.

### 6.1 Hydration: text, symbols and edges all arrive together

The index passes through three states and only the last one reasons: **documents** on disk,
**facts** under a key, and **hydrated state** in the engine. Hydration is the step from the
second to the third, and it is one operation, because the matcher joins across all three
levels of fact:

| Level | Hydrates as | Why it must be in memory |
|---|---|---|
| symbols and edges | the full relation set | every rule joins on them, and closure walks them |
| text | a pointer: source, offsets, hash | a citation needs the span, but not every span needs to be loaded |
| ontology layers | resolved, in authority order | validation runs first, so a rule cannot read a layer the loader rejected |

**Text hydrates as a reference and materialises on citation.** Span bodies are the only part
of the index whose size is measured in documents rather than in records — a hundred thousand
of them is gigabytes. So hydration loads their metadata, and the body is fetched when a
decision actually cites it, which is the same set the `findings` and `credibility` sections
will name. A bounded decision is what keeps memory bounded.

**Hydration is atomic and refusing.** Every fact is schema-checked on the way in. A fact that
fails is not dropped — dropping one silently changes a verdict — the whole hydration refuses
and names the fact, its key and the layer it came from. Half an index is worse than none,
because a rule reading it would conclude from absence.

**Hydration is deterministic and measured.** The same key produces the same hydrated state in
the same order, so the step can be cached and compared. Its cost is a number worth keeping,
because it is the one number that decides whether a session starts in a second or a minute,
and it is the reason §6.1 exists at all: hydration time is where the index's size stops being
theoretical.

**What it means for "no resident state".** Hydration is the state that exists during a session
and is gone after it. Nothing survives that was not re-derivable from artifacts, which is why
the phrase holds even though a session is now genuinely stateful while it runs.

### 6.2 Full hydration on first install, incremental on every change since

Two modes, distinguished by what they are allowed to assume.

**Full hydration is the first thing a new installation does**, and it is more than an index:
there is no ontology yet, so the build also induces the project's layers, proposes the types
it can see (§4.6) and writes a calibration report. That is the onboarding flow — `adopt` —
and its output is a candidate pack plus a report a person reads before anything judges.

**Incremental hydration covers everything that goes into or comes out of the target project**:
a change landing on a branch, a pull request arriving at the gate, a working tree during a
development session. All three are the same input — a set of changed paths — and the repo
already computes it.

| Mode | When | Scope | Cost bound |
|---|---|---|---|
| full | first install, a key change, a parser or analyser version change | the whole tree | minutes, once |
| incremental | a diff, either direction | the changed paths **plus their reverse closure** | proportional to the diff, not the tree |

**The delta is scoped by the reverse closure, because that is what a change can affect.** A
touched file re-derives its symbols, and then the things that point *at* them: callers, tests
that reach them, and the modules that import them. Without the reverse closure an incremental
pass would report a change as untested while the test that covers it sits one edge away —
which is the wrong-pass failure, not a stale one.

**The invariant that makes incremental legal: incremental(base, Δ) must equal full(new tree),
byte for byte.** That is testable, and it is the test to write before trusting any shortcut,
because every incremental system that goes wrong goes wrong quietly.

**Four things invalidate incrementality, and the key already knows three of them.** An
ontology or rule change may re-classify every fact; an analyser version change re-measures
everything; a parser grammar change re-derives structure. Those are all inputs to the key, so
a key change is a full rebuild by construction. The fourth is a corpus change — new settled
work products, new embeddings — which affects retrieval rather than the index, and invalidates
the retrieval facts alone.

## 7. Boundaries, and what crosses them

| Component | Owns | Boundary | What crosses |
|---|---|---|---|
| **sensors** | measurement | in-process library | facts, with the tool and version named |
| **sensing** | reading ambiguous text, and embedding it | HTTP to one provider | typed proposals and vectors, cached by prompt hash, logged per call |
| **engine** | entailment and the verdict | in-process, no network, no clock | entailments and derivations |
| **store** | artifacts | filesystem and `git` subprocess | documents |
| **projection** | operator queries | Postgres | rows, always derived |
| **surfaces** | CLI, MCP, dashboard | MCP over stdio; HTTP for the dashboard | the same ops table on every surface |
| **harness** | the model's tool loop | process boundary, `MCP` plus hooks | operations in, structured results out |
| **executor** | performing an order | the forge API, over a network | the action set in, a per-element record out |

One declaration drives three surfaces: an operation is declared once and rendered
as a CLI path, an MCP tool, and a dashboard action, so they cannot disagree about
what an operation is.

## 8. Flows

**Gate a changeset.** Parse the diff → sensors measure it → load the pack and the
index → forward to entailments → guard for eliminations and exemptions → rank →
decision document, naming `head` and `indexKey` → project to Postgres → comment.

**Run a slice.** Tree names the experiment and its pass signal → engine derives the
spec → a harness works in a worktree → tests decide, then the gate does → the
attempt records its verdict → a branch and a decision, never a merge.

**Operate the dashboard.** A person reads rows → a person edits an intent node →
the artifact is written first → `sync` projects it → the index key changes → the
next decision reads the new ontology.

**Index a repository.** Sensors measure every file and symbol → facts land with
`path#symbol` subjects → rules derive closures (imports, call graphs, test
reachability) → the census records coverage → the index is keyed and cached, and a
second run is a rebuild or a hit, never a guess.

## 9. Invariants and their enforcement

| Invariant | Enforced by |
|---|---|
| A verdict is deterministic | no clock, no randomness, no network in the engine; one total order on the agenda; a purity test |
| One matcher, so two directions cannot disagree | one rule AST, two indexes, one trait |
| Termination | triples only; no function symbols; finite constants |
| Absence is not zero | typed documents with optional fields; a decode test per artifact |
| A row has a document | a reconciler test: every projected row resolves to an artifact |
| Relevance is calibrated, not asserted | priors carry a rate, a sample and a source; `problems()` rejects a rate without a sample |
| A threshold names its source | a declared measure carries an analyser and version, and a mismatch with the facts it reads is rejected at load |
| A number in the verdict names its reference class | only `observed` (with a sample) or `derived` numbers are scored; model output is categorical, and a fact carrying both is rejected |
| A similarity is never arithmetic | only rates and counts written at build time enter a rule; a score is provenance, and a rule comparing one is rejected |
| A rule does not choose its own disposition | findings carry a kind; a policy maps kinds to orders, so a new rule cannot add a blocker |
| An absence claim requires coverage | a rule concluding from what is missing must first read the census, or the claim is `unproven` |
| No rule, no type | a declared entity type names the rules that consume it, and a type no rule reads is a draft |
| Every verdict carries an order | `pass` never coexists with a fired falsifier, and `unproven` never renders as a pass |
| An empty section says it is empty | sections render as explicit sentences; an absent key is a validation error |
| Resemblance is the weakest admitted ground | evidence classes carry declared weights, and custom may tip a balance but never remove or establish |
| A model cannot promote its own class | a fact whose declared class disagrees with its provenance is rejected; weight comes from the ontology |
| Settledness is recorded, not assumed | each historical work product carries an outcome and who settled it, and an unsettled one never labels |
| Only a fired falsifier eliminates | numbers may order questions and never retire a hypothesis; a rule that discards on a score is rejected |
| A verdict names the grade that carried it | each hypothesis records whether it was deduced, measured or stated |
| Retrieval is pinned by the index key | method, model, corpus snapshot and k are inputs to the key, so a replay repeats the same search |
| An id depends only on its identity tuple | no clock, no mutable field, no description, no "what else exists"; a test fixes the tuple |
| A label is minted once and frozen, and allocation is a lookup | re-running a producer yields the same labels; a duplicate is a validation error, never a suffix |
| Every record explains itself | `title` and `description` are required at creation, and a description names what would falsify the record |
| Time is passed, never read | the engine fails a test if it grows a clock; mechanical facts carry no timestamp, so two runs over one tree are identical |
| A model never decides | the engine has no HTTP client; a purity test proves it |
| Spend is visible and bounded | every model call is logged; an operation declares whether it spends; a per-session cap |

## 10. Why the whole is more than the sum

Three compounds, each worth more than the parts used to make it:

**Derivation rows × `ltree` × recursive CTEs = explainability you can read in a
query.** The structure of the database and the structure of the argument are the
same object. That is the hylomorphic property: a reviewer who can read SQL can read
the reasoning, and the engine's correctness is checkable by inspection rather than
by testimony.

**An index key × documents = replay.** Because entailments are a function of
inputs that are themselves documents, any verdict can be re-derived exactly, and
the cost is a rebuild rather than a re-run of a model. Replay is not a feature added
to the audit trail; it is a consequence of where the state lives.

**One rule set × several sensors × one ops table = one semantics everywhere.** The
same rules judge a pull request, index a repository and answer an operator's
question, because there is one fact shape and one matcher. Adding a sensor adds a
domain, not a subsystem.

Two things this design deliberately does *not* add, because each would split the
semantics: a second store that can answer without documents, and a second matcher
for the backward direction.

## 11. Deliberately deferred

| Deferred | Why it is safe to defer | What would force it |
|---|---|---|
| Incremental matching (memories, retraction) | naive re-derivation is deterministic and adequate at case scale | a code index where a cycle exceeds the test loop's budget |
| Semi-naive deltas in `closure` | recursion length is modest today | import or call-graph closure over a large tree, which §4.5 makes likely |
| Constraint solving for test selection | greedy selection is within a log factor | large hypothesis sets with expensive tests |
| Aggregation inside recursion | reducers are staged outside the recursive term | rules that need a fixpoint over an aggregate, such as fan-in over a closure |

## 12. Operations, from the person's side

High level on purpose: this says what a person experiences and what the system promises, not
how any of it is implemented. Each promise becomes an ADR when it is built.

### 12.1 Five surfaces, one verb each

| Surface | Shows | The one verb |
|---|---|---|
| review | the judgment, in sections | read it; overrule with a reason |
| inbox | open questions, each with what it would cost | answer, decline, or reassign |
| tree | intent, statuses, and which problems are `unproven` | edit a node, attach evidence |
| ontology | what the system knows, by layer and provenance | ratify or retire a proposed layer |
| policy | which findings bite and which verbs are licensed | tune a disposition, license a verb |

One surface per job is the whole UX argument. A reviewer never needs the inbox, and an
operator answering questions never sees an order.

### 12.2 Five things that happen while nobody is watching

| Activity | What it does | How a person sees it |
|---|---|---|
| execute | performs the order's elements, once each | a per-element record on the review page; a failure is shown, never silently retried forever |
| index | rebuilds the fact cache when the key changes | the key and its age, plus census coverage |
| project | copies documents into Postgres | the sync watermark, with the lag it implies |
| expire | retires questions nobody answered, ages precedent | the inbox shows age; `credibility` names a discount and its size |
| spend | counts model calls against a declared budget | the `costs` section, and a refusal when the budget is gone |

### 12.3 Seven promises, and how each is kept

| Promise | Kept by |
|---|---|
| nothing acts unlicensed | every order element names its licence, and the executor refuses one above its layer |
| nothing shows stale without saying | rows carry their key and digest; the page shows the sync watermark and the index age |
| nothing changes under you | a final decision is immutable; an overrule is a new decision that names the old one |
| nothing crosses a project boundary | indexes and retrieval are scoped to a pack lineage, and a cross-project precedent is not admissible |
| nothing is deleted silently | retention is a recorded state, and a purge names what it removed, vectors included |
| a collision is ordinary, not silent | concurrent work may touch the same file; git surfaces the conflict at merge and it is resolved first-come like any change. Derived state is never merge-resolved: the losing branch re-derives |
| spend is bounded and visible | a run declares a budget, questions and calls are refused past it, and `costs` reports what was used |

Three of these are worth more than the machinery behind them. *Nothing changes under you* is
what makes a stored verdict quotable six months later. *Nothing crosses a project boundary*
is the one that fails invisibly if it fails at all. And *spend is bounded* is what lets a
person leave a run unattended.

The collision promise is deliberately the weak one. Preventing collisions between agents
would cost more than it saves, and git already resolves them: two branches touching one file
conflict at merge, the first to land wins, and the second rebases. What is not negotiable is
that a conflict in *derived* state is never resolved by hand — an index, an extraction or a
generated schema is re-derived, because merging two derivations produces an argument nobody
made.

### 12.4 Every entity is manageable, and the verbs come from its class

Browsing and editing should feel the same for a slice, a rule, a question and a decision.
Two rules make that mechanical rather than a per-screen design.

**One browse shape for every entity.** Whatever it is, a record renders as: its `title` and
`description` (ADR-0031), its provenance — layered, or which sensor and version — its
status, and its links in both directions, what it cites and what cites it. That last pair is
what makes an OST browsable rather than a list: a slice shows its bet, its problem and its
decision; a decision shows the findings, rules and authorities behind it.

**The verbs come from the entity's class, not from the screen.**

| Class | Entities | A person may | Because |
|---|---|---|---|
| **authored** | tree nodes, layers, rules, policies | create, edit, retire | these are choices, so they are edited |
| **answered** | questions | answer, decline, reassign, expire | these are gaps in the evidence, so they are filled |
| **executed** | actions, execution records | read, retry a failed element | these happened, so they are not edited |
| **generated** | facts, derivations, spans, indexes | read only — change the inputs and re-derive | derived state is a function, not a document |
| **settled** | decisions | read, overrule | a verdict is quoted six months later, so it is immutable |

The single most useful consequence: there is no "edit a fact" button anywhere, and its
absence is legible because *generated* is a class rather than an oversight. The way to change
a fact is to change what produced it, which is the same discipline as ADR-0032's ids.

**A slice's lifecycle is the feature lifecycle**, and every step writes an artifact:

```
proposed ──▶ shaped ──▶ in hand ──▶ in review ──▶ landed ──▶ measured ──▶ retired
  tree        spec         run        decision      merge     pass signal    tree
 edits      derived     worktree     on a PR       by a       on the        node
                       (facty run)                person     corpus        closed
```

Each arrow is a state a person can see on the tree without opening anything, and two of
them are gates rather than steps: *in review* requires a decision with an order, and
*measured* requires the pass signal to have been evaluated. A slice sitting in *in hand* for
a week is visible as exactly that, which is the whole reason the lifecycle is explicit.

### 12.5 What is deliberately unspecified here

The write model's exact locking, the failure taxonomy in detail, schema versioning mechanics,
and where a budget is enforced. Those are implementation decisions with narrow blast radius,
and writing them now would fix choices that a first implementation is better placed to make.
The promises above are the parts a person would notice, which is why they are the parts
settled first.

## 13. What "sound" means here

A design is sound if each part fails in a way the system can name. The failure
modes are enumerated rather than prevented:

- a sensor is missing → the census says so, and rules see coverage rather than
  silence;
- a layer was never ratified → it does not judge, and the report names it as
  proposed;
- a rule is wrong → the derivation names it, and a fixture can replay it;
- a projection is stale → the row carries its key and digest, and the page says
  which;
- an index is stale → the key changed, so a rebuild is automatic;
- a claim was never read → `unproven`, never a pass.

That list is the actual claim of the architecture. Every one of them is a place
where the system reports its own ignorance instead of closing the gap with a
guess, which is the property that lets a person trust a verdict they did not read.
