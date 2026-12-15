# ADR-0019: Git as the system of record; LadybugDB as the embedded query view

**Status:** accepted in part (2026-12-02) — the substrate pivot, decided on
measurement. The LadybugDB query view is superseded by
[ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md); git as the
system of record stands.

**Deciders:** PO (the architectural direction and the one-database
requirement); the bake-off measurements (facty-bench `runs/`); the
substrate review (this session).

## The decision

Facty's persistence substrate becomes:

1. **Git is the system of record.** A case is a git branch (a worktree
   for concurrent sessions) of JSON artifacts — the canonical artifact
   model, in the file projection it always anticipated. Audit = the
   commit log. Replay = checkout. Time travel = any commit. Merge =
   git merge. TerminusDB's in-database branching was a database-shaped
   simulation of what git does natively.
2. **LadybugDB (embedded, the Kuzu lineage) is the query view** — a
   session-scoped, disposable materialization of the committed JSON,
   rebuilt at open like the sensing cache. It is never a second source
   of truth; there is nothing to sync. Cypher replaces WOQL as the
   query surface. No server process: the gateway becomes the only
   moving part.

## Context and history

Facty **began on LadybugDB plus a custom rules engine, and it worked**
— it was swapped for TerminusDB on the *untested assumption* that
in-db branching and symbolic logic would be the best fit. The
persistence bake-off (docs/research/persistence-bakeoff-2026.md) is
the test that assumption never had:

- **Parity**: all three implementable substrates (TerminusDB, the
  auto-ontology element model on Postgres, LadybugDB) expressed the
  canonical case — the full recursive derivation chain, including the
  multi-round chained derivation — with identical results, through
  adapters of 96/130/104 lines. The artifact model is
  substrate-portable by measurement.
- **The key principle the bake-off proved**: the symbolic reasoning
  never lived in the database. Forward/backward chaining, abduction,
  hypothesis pruning, constraint solving — all of it runs in
  deterministic Python (`engine.py`, `rules.py`); the substrate was
  always the fact store plus a query engine. All deterministic code is
  symbolic logic; the purism is preserved by construction and moves
  with the engine, not the store.
- **Scale**: the big-case benchmark (10k facts, identical data,
  production-shape load): LadybugDB bulk-loads in **~8 seconds**,
  embedded; the TerminusDB single-call HTTP insert **did not complete
  in 35 minutes** (killed; `runs/big_case.json`). A chunked-insert
  optimization may narrow the gap; the path — HTTP round trips plus
  server-side bulk processing — does not change.
- **LLM affordance** (the open question: which store do LLMs speak
  better?): the pilot (5 questions, one pass, GLM 5.3) is directional
  — Cypher 1/5 correct against WOQL 0/5, with most WOQL failures
  answer-format failures that never reached the server. Cypher needed
  only the schema in the prompt; WOQL needed the full canonical @type
  reference and still failed. n is small and the harness contamination
  (markdown fences) is named — the runner is committed for a bigger
  run — but the direction matches the training-data prior.
- **External validation**: OpenAI's Pando (openai.com/index/scaling-git-at-openai,
  2026-11-02) — the largest agent-driven codebase chose git-native
  (protocol-compatible, horizontally scaled backend) over any database
  for agent-scale branching. The reverse-centaur load profile breaks
  databases pretending to be git; the scaling path from here is a
  backend swap underneath the same protocol.
- **The Kuzu signal**: Kuzu archived 2025-10 ("working on something
  new"); LadybugDB is the renamed continuation — pip-installable,
  embedded, Cypher, native vector and full-text indices (verified live
  this session). The engine's exit cost stays one adapter, by the
  parity proof.

## Consequences

- Schema enforcement moves from the storage layer to the ops boundary
  (`schema.py` at the gateway — the only writer). Acceptable: the ops
  layer was always the enforcement surface philosophically.
- Concurrent writers serialize through the gateway (embedded DB is
  process-local) — already facty's model.
- TerminusDB retires with honors: its branching thesis got the product
  here and is preserved *as* git. The MCP/CLI/serve/web surfaces are
  untouched — the ops layer retargets behind the same interface.
- The WOQL query surface (the LLM read passthrough) becomes Cypher
  through the same read-only gateway path.

## Open items

- The production adapter (the 104-LOC pilot covers the driver ops;
  the full client surface — bulk loads, search, embeddings — is the
  migration's first PR).
- Worktree-per-case in the ops layer.
- The LLM-affordance experiment at larger n (the runner:
  `substrates/llm_affordance.py`).
- The migration itself: a program of PRs, each through the gate,
  dogfooding on facty's own repo — the case pack becomes a git branch
  before the CLI switches.

## Update (2026-12-14): the view is gone, the record is not

No crate references `lbug`, `kuzu` or `duckdb`. The engine holds facts in per-run
memory and the dashboard reads artifacts through `facty-store`. The view did not
survive for two reasons: its adoption never justified the weight it added, and it
wanted a database process where a session wants an index.

The artifact half of this decision is unchanged and still holds. git is the system
of record for bundles, the intent tree, decisions, review records and turns. What
replaces the view is
[ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md): entailments as a
cache keyed by a hash of the inputs it read, which is a projection of the
artifacts rather than a second store beside them.
