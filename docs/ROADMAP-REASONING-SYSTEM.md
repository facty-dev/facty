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

**Built (2026-12-15).** `crates/facty-gate/src/judgment.rs` derives the ten sections and
renders them twice; `Decision` carries them; `Check` gained `evaluated`, because an
unevaluated claim is not a pass. The example was run on two real changesets: merged PR #51
re-judged from its own diff (`unproven`, the description claim unread), and corpus case
`02-hollow-test` (`block`, its remedy named). Reading them produced two corrections, both in
§4.1.3 of the architecture: the analysis names the condition rather than the failure — it
first read *The changeset does not parse — held*, which contradicts itself — and it does not
repeat the outcome the issues column already carries. One gap was closed on the third read:
a block promised a remedy in its order and did not carry one.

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

**Built (2026-12-15).** `Finding` carries a `kind` and the claim it bears on; `verdict_of`
is §4.8's table in one function, and the verdict is derived rather than passed. The policy
lives on the ontology (`dispositions`), with `hard` immovable. The exit was demonstrated on
the corpus: `02-hollow-test` blocks on *Tests have real assertions: 0 assertion call(s) —
did not hold*, and `01-clean-feature` passes carrying five notes. Findings from the
**complexity measures** were not built: nothing in the gate's path runs the analyzer, and
`decide` must not spawn one, so `decide` now accepts facts a caller sensed elsewhere and the
index (stage 4) becomes that caller.

## Stage 2 — the order as actions (proof of principle)

**What.** Derive `comment`, `add_label` and `recommend_merge` as order elements with licences,
and execute them through the forge adapter with an idempotency key and a per-element record.

**Example.** The same pull request judged twice; the second run posts no second comment and
records `skipped: already done`.

**Exit.** Two runs produce one comment, and an element that would need a licence the pack does
not hold is refused rather than performed.

**Retires.** The risk that actions cannot be derived without the engine acquiring side effects.

**Built (2026-12-15).** `facty-gate/src/order.rs` is the executor: licence checked against
the verb before anything is performed, no key means no action, one record per element with
its severity. It reaches the forge through an `Actions` trait, so `facty-cli/src/act.rs` is
the only thing that performs one. The order now derives `comment`, `add_label` and
`recommend_merge`. Idempotency is a log (`order.jsonl` beside the review record) keyed by
`idempotencyKey`; the exit was demonstrated across two `CompletionLog::open` calls, which is
how two CI runs meet: the second reports `skipped: already done` and the forge sees one
comment. Declared but not built at the time: exclusions, and `merge` through the executor — no verb
that could conflict was derived until a policy licensed a merge. Stage 12 built the second
half: `merge` is derived when `.facty/auto-merge.json` licenses it, checked against the verb
before anything is performed, and refused when a pack claims to license it. Exclusions — an
element a later rule withdraws — are still not derived, and nothing has needed one.

## Stage 3 — layers with provenance and validation (proof of principle)

**What.** ADR-0030 in code: layers carry provenance and status, resolve in authority order,
and `problems()` becomes cross-layer.

**Example.** `adopt` on this repository writes a **proposed** layer for its conventions; a
person ratifies it; `problems()` reports a contradiction when a stated layer disagrees with a
sensed one.

**Exit.** A proposed layer changes no verdict; ratifying it does. A contradiction between two
committed layers is an error naming both.

**Retires.** The risk that the ratchet is a story rather than a state machine.

**Built (2026-12-15).** `Layer` carries provenance (`from`, `source`, `sensor`, `at`, `by`),
status, and statements whose fields are optional; `Ontology::resolved()` overlays the layers
that are in force in specificity order, and `decide` judges with that view. `problems()` gained
the cross-layer half: nobody ratified a sensed layer, a sensed layer with no source, two layers
with one name, and a same-provenance contradiction naming both layers.

The example was run end to end: `adopt` on a scratch repository wrote a proposed layer; the
gate then read a changed `src/app.py` as a file outside every tree and blocked; `ontology
ratify --by chart` put the layer in force; the same gate call then read the change as a source
change and said `unproven`. A contradiction was refused with *`rival` and `third` both state
`tests` and disagree, and both are sensed layers*.

One fault was found and fixed by running it: `problems()` validated the raw document, so a
document whose conventions live in a layer reported itself as having none, and ratification
was impossible. It now validates the resolved view (ADR-0030 §6).

## Stage 4 — the index, one language (proof of concept)

**What.** Structure, imports and test facts at symbol level for the language this repository
is written in — the §4.5 families, plus census coverage.

**Example.** This repository: symbols, imports, test files, and an unparsed file deliberately
included so the census has something to report.

**Exit.** Two runs over the same tree produce byte-identical facts; the census names the
unparsed file; a symbol's span resolves to the right lines.

**Retires.** The risk that the index is either too coarse to answer anything or too fine to
afford.

**Built (2026-12-15).** `facty-gate/src/index.rs` indexes Rust with `syn` and produces
`defines`, `kind`, `span`, `package`, `imports`, `uses`, `test`, `test_fn`, `asserts` and
`unresolved_import`; `facty index <dir>` runs it. Measured on this repository: 134 files, all
parsed, 7,104 facts, 1.2 s wall, two runs byte-identical, every fact id unique.

The exit was demonstrated on a fixture tree whose line numbers are known by hand (a `struct`
on lines 3-5, a `fn` on 7-9) with a deliberately broken file, so the census had something to
name. Reading syn's own source changed the code twice: a statement macro reaches
`visit_stmt_macro` rather than `visit_expr_macro` (assertions counted zero until fixed), and
`Visit` is not a default feature. Both are in `docs/research/deps-log.md`.

## Stage 5 — rules over the index (proof of concept)

**What.** `untested change`, `blast radius`, `hollow test`, and the richness rules, over the
real index.

**Example.** A pull request that deletes a test while leaving the code it covered — the
`untested change` finding fires, and the covering test is found through an import edge rather
than a naming coincidence.

**Exit.** The finding cites the symbol, the test that used to reach it, and the claim it
supports. A repository with no tests at all produces `unproven` rather than `block`.

**Retires.** The risk that the rules are portable in theory and parochial in practice.

**Built (2026-12-15).** `facty-gate/src/rules.rs` implements *untested change*, *blast
radius*, *no suite* and *partial index* over the index's facts, with `touched_lines` supplying
the line-level join from the patch. `facty gate --repo-dir <checkout>` indexes and hands the
facts in; without a checkout the rules say nothing rather than concluding from an absence.

The exit was demonstrated three ways. A crate whose test was deleted, judged from its own
patch: *src/lib.rs#build lost its test: tests/it.rs was deleted, and it reached this code
through `demo`* — symbol, test and claim in one sentence. A repository with no tests at all
produces `unproven` on a richness finding and nothing hard. And reach is an import edge: a
test file named after the symbol that imports nothing does not count, while one that imports
the module does, both asserted in `tests/rules.rs`.

Not built, and named: the *hollow test* index rule. The diff-level check already establishes
that claim, so a second rule would double-report one defect. When the matcher lands and the
rules move into a pack, the two become one rule with two premises.

## Stage 6 — hydration, then incremental (proof of concept)

**What.** The keyed cache, full hydration, and incremental hydration scoped by reverse closure
— with the equality invariant asserted before it is trusted.

**Example.** Two commits on one branch: full hydration of the second, incremental from the
first, and the two states compared byte for byte.

**Exit.** `incremental(base, Δ) == full(new)` for that pair, and for a change that touches a
test only, and for one that touches nothing reachable.

**Retires.** The risk that incremental hydration is a wrong-pass generator.

**Built (2026-12-15).** `index::key` hashes the tree and the resolved ontology; `Cache` keeps
one file per key; `hydrate` reads back or builds. `incremental` re-reads the changed paths and
their reverse closure over `imports`/`uses`, keeps what could not have moved, and drops the
facts of a file that is gone.

The exit was demonstrated as the roadmap asks — the whole index compared, not a count — for
five deltas: a source edit, a test-only edit, an added file nothing imports, a deletion, and a
file that stops parsing. Writing the comparison found the bug it exists to catch: the redo
list re-added a deleted file and recorded a gap for it, so a deletion became a phantom
failure. It also covers the case a cache gets wrong by re-deriving what did not move: no
change at all.

Measured: full index 1.2 s, cached hydrate 0.12 s on this repository, identical bytes.

## Stage 7 — credibility and authorities (proof of concept)

**What.** Evidence classes with declared weights, and authorities drawn from settled work
products with recency decay.

**Example.** A pull request that contradicts a settled decision on the same code path: the
contradiction is a finding, the authority is listed as `custom` with its age, and the
credibility section says why it was discounted.

**Exit.** A decision that cites a neighbour names it as an authority rather than as a reason;
a decision with no authorities renders "none cited".

**Retires.** The risk that similarity creeps back in as evidence without a class.

**Built (2026-12-15).** `Class` carries the five ADR-0034 classes with declared weights, and
only `direct` may eliminate. Settled work reaches the gate as facts from the review store, so
a precedent is cited with its class and its age; a precedent that re-touches a refused path
raises `contradicts-settled`, which is `soft` because the earlier refusal may have been about
a different defect.

Both halves of the exit are asserted: a cited neighbour appears in the authorities section with
`custom` and its age and is absent from `reasons`, and a decision with none renders the
sentence "none cited" in the comment. Two faults were found by running it on this repository's
own records: every `touches` fact shared one id, so each pull request kept only its first path;
and a finding sourced from history was weighed as `direct` in the credibility section.

## Stage 8 — the inbox (proof of concept)

**What.** Questions become visible and answerable: `open → asked → answered | declined |
superseded | expired`, with cost and the person who declined.

**Example.** A changed endpoint with no visible auth check raises the question "is auth
enforced upstream?"; a person answers with a fact; the verdict changes from `unproven` to
`block` or `pass`.

**Exit.** Answering re-derives without a rebuild, the answer is a fact with a source, and a
declined question is visible as declined rather than missing.

**Retires.** The risk that the abduction loop cannot actually be driven by a person.

**Built (2026-12-15).** `facty-gate/src/questions.rs` gives a question its states, its claim and the
registry's falsifier; `facty-store/src/questions.rs` is the inbox on disk, one file per question;
`facty inbox | answer | decline` are the verbs, and `gate --inbox <dir>` reads answers as evidence
and writes the questions it leaves behind.

The exit was demonstrated through the CLI. A keyless run of a documented change is `unproven` and
leaves `q:description-mismatch [open]`; `facty answer … --by chart` makes it answered, naming who;
the next run with `--inbox` reads it and returns `ready`, with the trace line
"description-mismatch was settled by an answer: answered by chart: the body says build now returns
two". A decline prints as declined, settles nothing, and the verdict stays `unproven`.

Two faults found by running it: the checks were moved into the document *before* answers were
applied, so an answer changed nothing; and `answer` was still on the list of Python commands the
CLI apologises for.

## Stage 9 — retrieval as a prior, never as a verdict (proof of concept)

**What.** `pgvector` retrieval over settled work products producing an `observed` rate with a
sample at index-build time, and the trap it must not fall into.

**Example.** Ten nearest settled cases, of which seven shared a verdict: the prior is recorded
with `k=10` and used to *order* questions, never to eliminate a hypothesis.

**Exit.** A rule that compares a similarity is rejected; a neighbour set containing the case
under judgement is rejected; a replay with the same key reproduces the neighbour set.

**Retires.** The risk that the statistical route quietly becomes the reasoning route.

**Built (2026-12-15).** `pgvector` 0.8.0 is installed for this host's Postgres 17, built
from source because the Homebrew bottle targets 18 and 19 (the commands and the reasoning
are in the deps log). `facty_gate::prior` is the judge and `app::services::retrieval` is the
query: a corpus of settled work products with a `vector(1024)` column and an HNSW index, the
`<=>` pass that excludes the subject *in* the query, a corpus digest, and a pinned pass keyed
by subject, model, snapshot and `k`.

The three exit criteria, each proved by a test that would fail if it were removed. A
prior-shaped fact that offers a distance is dropped before any rule sees it and named in the
trace (`facty-gate/tests/prior.rs`, through `decide`); a neighbour set containing the subject
is refused, as is one a model settled or one that lists fewer neighbours than `k` promised
(`prior.rs`); and a replay reads the pinned set instead of recomputing it
(`facty-serve/tests/retrieval.rs`, against the real index).

The embedding call is `SenseCache::vector`, beside every other model call: the same cache
directory, the same `llm-calls.jsonl` ledger, the same `Unpinned` refusal on a miss without
`FACTY_SENSE=live`, and a key that says `vector` where a reply's says `text` so the two cannot
collide. `cargo xtask serve embed` reads the review records into the corpus and then pays only
for rows with no vector. Run against this checkout it read all fourteen records, found none
settled — the tree records no landing yet — and said so rather than labelling them, which is
the distinction the stage exists to keep.

What the stage does not do: it does not run the pass on a schedule, and it does not choose
`k`. Both are policy for whoever builds an index, and the pinned key records whichever they
choose.

## Stage 10 — the tree and the slice lifecycle (MVP)

**What.** The feature lifecycle from §12.4, visible: proposed, shaped, in hand, in review,
landed, measured, retired.

**Example.** This roadmap's own first slice, taken through every state, with its pass signal
evaluated on the merged result.

**Exit.** A person reads the tree and knows what is in hand and what is waiting, without
opening a pull request.

**Retires.** The risk that the OST is a diagram rather than a workflow.

**Built (2026-12-15).** `facty-store/src/phase.rs` derives the seven states from artifacts:
a spec makes a slice shaped, a run record puts it in hand, a decision *with an order* puts it
in review, `landed_at` makes it landed, an outcome makes it measured, and an abandoned bet
retires it. `Story` counts what is in hand and what is waiting; `facty strategy tree` prints
that line above the tree, and the dashboard's slice page leads with the phase.

The exit was demonstrated as the roadmap asks — one slice through every state — with the two
gates asserted at the moment they refuse: a decision whose order was cleared leaves the slice
in hand, and only the same decision with an order moves it to in review. On this repository the
tree reads *8 slice(s): 0 in hand, 4 waiting, 4 settled*.

Two things the work needed that the design did not name: `Experiment.landed_at`, because a
merge is the one state no other artifact implies, and a `landed_at` column with its migration,
because the projection census refuses a model field with no column.

## Stage 11 — the projection and the five surfaces (MVP)

**What.** Postgres projection of sections and findings; the review page, the inbox, the tree
browser, the ontology page, the policy page.

**Example.** An operator who does not read code ratifies a proposed layer and answers two
questions from the inbox.

**Exit.** Every row a page shows resolves to a document; the sync watermark is visible; a
stale projection says so.

**Retires.** The risk that the operator experience is a second-class rendering of a
developer's tool.

**Partly built (2026-12-15), ahead of the stage that owns it.** The review page is the third
rendering of the judgment: it reads the same ten sections the comment and the CLI do, with a
map at the top, the question each section answers, and each line marked held / failed /
not evaluated. Beside the document it shows what a run *did* about the order, from the
executor's log, because an operator checks that rather than the recommendation.

The ontology page shows the layer stack — who read what, where, and who accepted it — and the
disposition policy, and reads its shape from `resolved()` rather than the raw fields.

The tree browser is the Strategy screen, which is where it always was: the tree with nesting,
statuses, the stage rail and an `unproven` problem marked as such. What this stage still owed
was the Postgres projection of sections and findings, and a watermark that makes a stale
projection say so.

**The inbox screen (2026-12-15).** `/inbox` lists the questions the gate could not answer, each
with what would settle it, and two writes behind it: answer (`the claim holds` / `it does not`,
with what you saw and your name) and decline (with a reason). Both go through the same store as
`facty answer`, so the page and the terminal cannot disagree about who settled what. A settled
question stays on the page as a record rather than a request. Reading the rendered page found two
faults: the falsifier was printed twice — in the question and again beneath it — and a settled
question still asked what it would take, in the present tense, months after the answer.

**The projection, and a watermark that is a digest (2026-12-15).** `judgement_sections`,
`judgement_lines` and `judgement_findings` hold the document as rows, which buys the two
questions one record cannot answer: which *kind* of finding the gate keeps making — the ratio a
disposition policy is argued from — and which of the ten sections ever comes out empty. Both are
tables on `/reviews`, beside the claim ledger.

`projection_syncs` holds a digest of the artifacts each projection was derived from, and the
watermark compares it with what is on disk now. A digest rather than a clock: a hand-edited
`strategy/tree.json` that parses to the same nodes is still a tree the projection has not seen,
and a re-review that changed nothing is not behind. A projection that never ran and one that is
behind are different sentences, and neither renders as a table of zeros: a page with records and
no rows says they have never been projected. The report appears where the question is asked —
`cargo xtask serve sync` prints both projections' state — and deliberately not on `/strategy`,
which reads the artifact and never the rows.

**The policy page (2026-12-15).** `/policy` states the four kinds of rule the gate enforces:
what a finding becomes (the dispositions, each marked as stated by this document or in force by
default), which verbs need an authority and who holds it, whether merging is licensed and by
whom, and the five evidence classes with their weights and which of them may eliminate a
hypothesis. It reads `facty_gate::Ontology`, so the page cannot disagree with the gate about what
a rule means. Rendering it found two faults, both fixed: with no ontology the disposition table
was empty, which reads as *nothing is permitted* when in fact every default is in force; and the
meaning column described a disposition's consequence rather than its kind, so a repository that
stated `soft: withhold` contradicted its own row.

## Stage 12 — calibration and the first auto-merge (MVP)

**What.** Weights calibrated on merged pull requests and the seeded corpus, then auto-merge
licensed by a policy layer rather than a flag.

**Example.** Twenty consecutive merges with no human comment, one seeded defect caught, and
one false rejection that is then traced to a weight.

**Exit.** The three numbers that matter are measured and published: misses on the corpus,
false rejections on merged work, and attention per merge. A policy change re-derives verdicts
rather than editing history.

**Retires.** The risk that the system explains well and decides badly.

**Partly built (2026-12-15).** Two of the three halves exist.

*Auto-merge is licensed, not switched on.* `.facty/auto-merge.json` became a policy artifact
(`enabled`, `licence`, `by`), and the executor gained the `merge` verb: the policy layer adds
the element, the licence is checked against the verb before anything is performed, and a
pack-licensed merge is refused. The default flipped with it — no policy file means no licence,
where the old switch was on unless a repository opted out — which is the bug this stage found
rather than introduced. This repository's own opt-in was migrated to name who stands behind it,
so CI's auto-merge path keeps working.

*The numbers are published.* `facty calibrate-prs --report <path>` writes the three headings the
roadmap names, with false rejections measured from the sample and the two it cannot measure
stated as gaps with the step that would fill them. A report that omitted the third would read as
though it had been measured.

*The third number, and the table behind it (2026-12-15).* `attention per merge` is measured over
the sample the other two numbers use — `(blocked + unproven) / sampled` — because every pull
request in that sample is merged by construction, so the denominator is merges and not reviews.
The report also gained the measurement stage 7's declared weights were waiting for: per class,
how many decisions believed it and how many of those refused work that shipped, with the
declared weight beside the measured rate. The two columns are deliberately different columns,
because the weight is the same in every repository and the rate is what believing that class
cost *here* — and changing it is a policy edit, so the verdicts re-derive rather than being
rewritten. Claims are named the same way, in the registry's words with the slug beside them.

What stays a gap: the corpus half of the first number whenever no labelled corpus is passed,
and any weight that would be fitted from a sample smaller than the one the report prints.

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

---

## Appendix A — the starting state, so nothing is rebuilt

What exists today and is good: `facty-model` (typed artifacts, serde as the schema gate,
`schemars` for JSON Schema), `facty-engine` (chain, prune, rank, verdict; a purity test that
fails the build on a network, clock or random dependency), `facty-bundle` (Ed25519 signing and
verification), `facty-store` (git-backed case and review records), `facty-git` (subprocess
`git`, worktrees), `facty-gate` (diff parsing, ontology, facts, the sensing client, the `pmat`
sensor, the reason registry, `decide`), `facty-author`, `facty-forge` (GitHub REST),
`facty-cli` (ops registry, `run` loop, hook handler, `adopt`, `calibrate`), `facty-serve`
(dashboard, Postgres, migrations) and `xtask`.

What does not exist, by stage:

| Stage | Missing piece to build |
|---|---|
| 0 | `Decision` has `reasons`/`checks`/`trace`, not sections; the comment renderer composes its own prose |
| 1 | finding kinds and the disposition policy |
| 2 | order-as-actions, the executor, idempotency records, licence checks |
| 3 | layers with provenance and status; cross-layer `problems()` |
| 4 | any structure, import or test fact; the census at that scale |
| 5 | rules over an index; the richness rules |
| 6 | the index key, the on-disk cache, hydration, incremental |
| 7 | evidence classes in the document; authorities from settled work |
| 8 | the question lifecycle and any inbox |
| 9 | spans, embeddings, retrieval |
| 10 | the slice lifecycle as states |
| 11 | sections in Postgres; the five surfaces |
| 12 | calibrated weights; a policy layer licensing verbs |

## Appendix B — the decisions this plan implements

| ADR | What it settles | Stages |
|---|---|---|
| [0027](adr/0027-datalog-facts-and-a-rete-shaped-orchestrator.md) | facts and rules as data, the orchestrator owns abduction, entailments as a cache | 4, 6 |
| [0028](adr/0028-engine-internals-one-matcher-three-modes.md) | one matcher, three modes, naive until measured | 6, 9 |
| [0029](adr/0029-condition-vocabulary-atoms-operators-measures.md) | atoms, operators, declared measures, stratified negation | 4, 5 |
| [0030](adr/0030-ontology-layers-provenance-and-the-ratchet.md) | layers, provenance, the ratchet as a state machine | 3 |
| [0031](adr/0031-numbers-name-their-reference-class.md) | numbers name a reference class; model output is categorical; three grades of justification | 1, 7, 8, 9 |
| [0032](adr/0032-identity-and-labels.md) | identity, labels, 96-bit hashes | everywhere |
| [0033](adr/0033-retrieval-is-evidence-not-confidence.md) | retrieval is sensing; a score is never arithmetic | 9 |
| [0034](adr/0034-preponderance-weighs-the-survivors.md) | falsification removes, preponderance selects, five evidence classes | 7, 12 |
| [0035](adr/0035-the-verdict-reads-as-a-judgment.md) | the decision's sections and the verdict vocabulary | 0, 1 |
| [0036](adr/0036-an-order-is-a-list-of-actions.md) | the order as licensed actions with an executor outside the engine | 2 |

## Appendix C — running this unattended

**Read order.** This document, then [REASONING-SYSTEM.md](REASONING-SYSTEM.md) §4 through §6,
then the ADRs in Appendix B, then `AGENTS.md` for the repo's own rules. Do not read the whole
architecture document first; stages 0–2 need §4.1 and ADR-0035/0036 only.

**Work one stage at a time, in order.** Stage 0 completely, then 1, then 2. If time remains,
take 3 or 4 — not both. Finishing two stages with their exit criteria met beats starting four.

**Definition of done for a stage**, all four:

1. the exit criterion in its block is demonstrated, with the command output or test name that
   shows it;
2. behaviour changes have covering tests — the gate blocks a changeset whose source changes
   are not accounted for by tests;
3. `cargo xtask lint` is clean (fmt, clippy with warnings denied, the complexity and debt
   ceilings, which must not be raised);
4. the architecture doc is updated where reality differs from it, and the difference is named
   rather than quietly absorbed.

**Stop and report, rather than decide, when:**

- the exit criterion cannot be met without changing an ADR — decisions are the PO's;
- stage 0 shows the section shape is wrong — that is the most valuable finding available, and
  it must not be papered over;
- a dependency is needed: read its official docs first (rule 8), log it in
  `docs/research/deps-log.md`, and prefer the one already in the workspace;
- a test fails for reasons that predate the stage — record it, do not paper over it.

One such failure is known before you start: `cargo test --workspace` panics inside insta in
`every_corpus_case_decision_matches_its_snapshot` when tests run in parallel, and passes when
run alone or per crate. It reproduces with no new code present, so it is not yours. Note it and
carry on.

**Branch.** All of this lands on `feat/reasoning-system`, so the work can be reviewed as one
change set. Do not merge it, do not push it, and do not branch per stage — a stage that needs
its own branch has been cut wrong.

**Guardrails.** Commit as you go, one commit per coherent step, message naming the stage. Do
not merge anything; merging is a person's decision. Do not push. Do not edit `AGENTS.md`'s
rules, `docs/adr/`, `docs/prd/` or `docs/discovery/` — those are decisions, and this plan is
subordinate to them. Do not add a model call anywhere outside `facty-gate/src/sense.rs`; that
is the one client, and a second one is a bug.

**Report at the end**, per stage attempted: what was built, the evidence that the exit
criterion was met, what was not done and why, and anything that surprised you. A stage that
was started and not finished is reported as started and not finished, with the reason — that
is more useful than a claim.
