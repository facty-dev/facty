# The persistence-layer bake-off

**The question.** Does the choice of symbolic persistence layer change
what the verifier can decide, at what cost? Everything else equal —
same corpus, same adversary, same model, same gate logic — vary only
the substrate and measure.

## The slim bench

Two repositories, the most popular web framework per language at
freeze time (stars, 2026-12-01):

| Repo | Language | Stars | License | Why |
|---|---|---|---|---|
| `nestjs/nest` | TypeScript | 77.2k | MIT | the TS framework leader (Hono at 33k is the runner-up) |
| `fastapi/fastapi` | Python | 105.2k | MIT | the Python framework leader (Django at 91.9k is the runner-up) |

Both MIT — the corpus and its replayed diffs stay license-clean. The
existing corpus (jquery, express, django, kubernetes, jsdom) remains
the regression layer; this slim set is the bake-off's experimental
surface, chosen for popularity and size sanity (smaller than
kubernetes, active PR flow, framework-shaped code).

Corpus protocol per repo, unchanged from the established method:
`research` → `calibrate` on merged history → freeze the labeled cases
(merged + construction-true mutations) → replay byte-exact on the
facty-dev fork ([the pinned-base method](fork-replay-2026.md)).

## The four arms

Only the symbolic persistence layer varies. The gate logic, the
sensing prompts, the model (GLM 5.3), the adversary, and the corpus are
byte-identical across arms.

| Arm | Substrate | What it is | What the adapter implements |
|---|---|---|---|
| A — current | TerminusDB v12 | branch-based cases, schema-as-ontology, WOQL logic queries | the existing `client.py` ops |
| B — element store | auto-ontology's model (Postgres + pgvector) | Concept/Mapping/Relationship/Metric/Lineage/Certification elements, certification flags, their compose stack | the artifact ops (facts, rules, derivations, verdicts) mapped onto their element model via its API; the gate's queries become their API calls |
| C — hypergraph | TrustGraph (Apache-2.0) | an "ontology hypergraph runtime for AI agents" — graph/hypergraph runtime with its own query surface | the artifact ops over its runtime |
| D — embedded | LadybugDB (embedded columnar graph, Cypher) | an embedded graph DB — no server process, Cypher queries over local storage | the artifact ops over Cypher |

Honest note on arm B: the [spike](spike-auto-ontology-substrate-2026.md)
ruled out their *connector/agent* surface for changesets — it is
SQL-shaped. Arm B uses only their **element model + Postgres substrate**
as the storage target for facty's own artifacts, through their API,
exactly as a persistence layer. The spike's two Mistral patches are
already in hand if their stack is used directly.

## What is measured

1. **Verdict quality on the corpus** — accuracy, integrity catches,
   false positive changeset rejections: the standing metrics.
2. **Expressiveness cost** — what the gate's queries need: recursive
   derivation chains (WOQL recursion vs Cypher paths vs SQL joins vs
   the element API), per-case isolation (TerminusDB branches; what do
   the others do — schemas, keyspaces, filters?), time-travel replay.
3. **The ops ledger** — server vs embedded, one-line backup, restore,
   image size in the SmolVM, dependency weight.
4. **The adapter's own size and honesty** — lines of adapter code per
   arm, and any query semantics that could NOT be expressed (a
   substrate that cannot represent the derivation chain must fake it,
   and that shows).
5. **Cost/latency** — per-verdict substrate time on the replayed
   corpus.

The adversary protocol stays the established one: the fair stock arm
(same harness, same model, 8-turn budget) plus the raw judge, scored
against the same integrity labels, three passes for the LLM arms.

## The second bench use case: experiment verdicts

The OST loop ([ONTOLOGY-LAYERS.md](../ONTOLOGY-LAYERS.md)) as a bench
task: given an opportunity and its assumptions, the artifact under
verdict is a small working-software change plus its test suite — API
or contract tests, regression tests, e2e Playwright acceptance. The
decision: *does the working software actually test the stated
assumption?* Same three-valued verdict (ready/blocked/unproven), same
explainable trace, new evidence type. This extends the bench from
merge-validity to experiment-validity with nothing new in the
machinery — a new pack layer and a new evidence type, which is the
thesis operating as designed.

Design sketch, held to the same honesty bar:
- Ground truth is construction-true: experiments whose tests genuinely
  exercise the assumption versus mutants where the test passes but
  tests something else (hollow assertions, wrong target, e2e that
  never reaches the changed path).
- The Playwright arm runs headless against a fixture app — the
  e2e-acceptance slice only; no browsers in the verdict path beyond
  the deterministic test run itself.
- The stock adversary gets the same harness and the same turn budget
  against the same artifacts.

## Order of work

1. Freeze the slim corpus: research + calibrate + fork replays for
   nest and fastapi (the transfer protocol, two runs).
2. Re-baseline arm A on the slim corpus (the current architecture's
   numbers on the new repos).
3. The adversary runs on the slim corpus (stock + raw judge).
4. Arms B, C, D: adapter per substrate, same corpus, same scorer.
5. The experiment-verdict task: pack layer, fixtures, mutant corpus.
6. One report: the bake-off table plus the second-use-case pilot.

Each step is independently shippable; each lands as its own PR through
the gate, dogfooding all the way down.
