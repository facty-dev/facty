# ADR-0027: Datalog facts and rules, a Rete-shaped orchestrator, entailments as a cache

**Status:** accepted (2026-12-14). Replaces the LadybugDB view from
[ADR-0019](0019-git-system-of-record-ladybug-query-view.md); the artifact half of
that ADR stands.

## Context

`facty-engine` publishes a deliberately narrow shape: it chains, prunes, ranks and
decides over facts held "in per-run in-memory indexes — there is no query engine
and no resident state", and `tests/purity.rs` fails the build if the crate grows a
network, clock or random dependency.

ADR-0019 made git the system of record and LadybugDB the embedded query view over
the artifacts git holds. The view is no longer there. No crate references `lbug`,
`kuzu` or `duckdb`, while `AGENTS.md` rule 12 and `docs/ARCHITECTURE.md` still
describe it. It was dropped for two reasons that have not changed: its adoption
never justified the weight it added, and it wanted a database process where a
session wants an index.

Two pressures now point the same way. Ontology reach is deepening: the sensors
already emit facts whose subject is `path#symbol`, so the granularity exists and
what is missing is coverage. Indexing a codebase brings relations that need a
fixpoint — imports, call graphs, which tests reach a function — and the current
single-hop conditions cannot express a transitive closure at all. In parallel,
orchestration moves state between processes: many agents, branches, pull
requests, CI tasks and pipeline steps. State that has to move must be a value
with a key, not a handle on a running engine.

## The decision

**1. Facts and rules are Datalog-shaped, and Datalog is the serialisation
format.** A fact is `subject, predicate, values`; a rule is `when → then` with an
id and a salience. A pack has to be readable and diffable without running an
engine, so the format carries the meaning and the evaluator is an
implementation detail. That keeps the evaluator swappable — facty's own fixpoint
or a library's — without moving the artifact.

**2. The orchestrator owns abduction and runs over a fact/rule network.** Ranking,
hypothesis status, confidence, question opening, discriminator selection and the
verdict envelope are non-monotonic: a new fact can retire an explanation, and
preference is not a truth value. None of that can live in a deductive layer
however the rules are written. Matching and closure belong there; judgement stays
in the orchestrator, and the network it runs over is Rete-shaped — alpha and beta
nodes holding partial matches so a delta touches only what it reaches.

**3. Recursion belongs to the vocabulary.** Transitive closure is not a special
case bolted onto the engine. It is the first capability the condition vocabulary
lacks, and a fixpoint is the mechanism that supplies it, so it belongs to the
rule language rather than to a later feature.

**4. Entailments are a cache, never a store.** The index is a pure function of
`sha256(tree ⊕ ontology ⊕ rules ⊕ pack versions)`. It lives in memory during a
session, folds to disk between sessions, and rebuilds when the key changes. A
verdict cites the key it read, so a replay proves it used the same inputs.
Dependency tracking is deliberately not attempted: an over-invalidated cache costs
a rebuild, and an under-invalidated one produces a stale verdict without saying so.

**5. git carries what a person authored or a gate judged; the cache carries what
is cheap to recompute.** Bundles, ontologies, rules, the intent tree, decisions,
review records and turns are artifacts. Derived facts, entailments, closures and
index snapshots are not. Branching reasoning therefore means branching evidence
and rules, which is what git is good at. Merging two derivation graphs would be a
semantic merge that git cannot perform: it would union them and leave both
derivations of one fact standing with nobody choosing.

**6. Postgres is the operator's projection.** The console has to serve people who
never open a terminal, so everything they read queries Postgres. The invariant
that keeps this safe is direction: document first, row second, and every row
reproducible from documents. A row whose document does not exist is a bug,
because from that point on replay cannot reproduce it. `cargo xtask serve sync`
is the reconciler, and a page shows the watermark it last reached.

## Consequences

The engine's contract changes, and the change is smaller than it reads. "No
resident state" becomes "no state that is not a pure function of committed
artifacts". Determinism is unchanged; what is new is that the derivation set has a
name and can be cached under it.

The dependency invariant is amended. `facty-engine` keeps depending only on
`facty-model`, serde, serde_json and sha1 today, and either a Datalog evaluator or
an in-house fixpoint becomes a dependency in the crate that owns the verdict.
`tests/purity.rs` should keep forbidding network, clock and randomness, which is
the part of that invariant with teeth. If rules are authored as Datalog source
rather than typed structs, salience and ids become columns and the artifact model
no longer describes its own contents; the schema gate still validates what a pack
signs, so the cost is editorial rather than structural.

Rete and Datalog's semi-naive evaluation are the same idea applied twice — nodes
cache partial matches, deltas propagate — so one mechanism can serve matching and
closure. The implementation is nonetheless ours to write: no maintained Rete
engine is currently available in either ecosystem this project would use.

Auditability gains a requirement. A record that names a commit but not an ontology
and an index key proves it read the same tree; it does not prove it read the same
rules. `ReviewRecord` and the decision document should name all three.

## Validation

- Rebuilding an index twice from one tree and one pack produces identical bytes.
- A verdict replays from its index key with the engine's purity test still green.
- A closure question — which tests reach this function — is answered by rules,
  not by new Rust.
- For every Postgres row the dashboard shows, the document it projects exists.

## Related Decisions

[ADR-0019](0019-git-system-of-record-ladybug-query-view.md) (git as the system of
record; the view it named is replaced here),
[ADR-0021](0021-orchestration-schema-postgres.md) (the relational projection),
[ADR-0024](0024-a-judgement-is-claims-and-falsifiers.md) (claims and falsifiers),
[ADR-0018](0018-harness-invoked-verification.md) (verification between turns),
[ADR-0026](0026-facty-coordinates-the-model-is-a-client.md) (the model as a client),
[ADR-0028](0028-engine-internals-one-matcher-three-modes.md) (the matcher interface
and the three modes).

## Update (2026-12-14): two principles the substrate has to satisfy

**Reasoning is first; the store is chosen per need.** A storage-first system lets
the store's query language decide what can be expressed — WOQL, Cypher, whatever
the engine offers — and reasoning becomes what fits inside it. That is why graph
databases were rejected: storage first, with reasoning bolted on. The test is one
line: can the store be replaced without editing a rule? If a rule has to be
written in the store's dialect, reasoning is not first. Postgres holds the triples
and the operator projection, git holds the artifacts, and a keyed cache holds the
entailments, because each is chosen to serve the model rather than to define it.

**Choose a dependency boundary by coupling times frequency.** Anything the engine
touches per fact or per rule activation belongs in-process, which means a
directly linkable library rather than a subprocess: the matcher, the rule AST,
canonical ordering, and an analyser that emits facts for the ontology directly.
Anything coarse or hazardous belongs across a process boundary, where the boundary
is a feature rather than a constraint: `git`, a whole-repository analyser run, a
model call. The point of the rule is that a process boundary at high coupling
constrains the interface for no gain, and a process boundary at low coupling is
free.

## Revision History

- 2026-12-14 — created, replacing the LadybugDB view and defining the substrate
  the orchestrator reasons over.
- 2026-12-14 — recorded the reasoning-first criterion and the linkage rule of
  thumb.

