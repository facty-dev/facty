# The persistence-layer bake-off

**The question.** Does the choice of symbolic persistence layer change
what the verifier can decide, at what cost? Everything else equal —
same corpus, same adversary, same model, same gate logic — vary only
the substrate and measure.

## Results (2026-12-02, every run complete)

### The slim corpus: the gate vs the adversaries

147 labeled cases (69 nest, 78 fastapi: merged originals, exempt
strata, and construction-true mutants), scored keep-first-deduped.

| Arm | nest accuracy | nest false rejections | fastapi accuracy | fastapi false rejections |
|---|---|---|---|---|
| **F_engine (the shipped gate)** | 55/69 (80%) | **2** | 62/78 (79%) | **0** |
| stock vibe-cli (8 turns, tools) | 54/69 (78%) | 8 | 48/78 (62%) | 21 |
| A_one_shot (raw judge) | 37/69 (54%) | 32 | 33/78 (42%) | 45 |

The fair agentic arm reproduces the fork-corpus shape at scale: it
catches more mutants than the gate (5 misses vs 27 — the M3
smuggled-source family, the gate's known sensing-leniency gap and the
next ratchet item) but over-blocks 29 clean changesets to the gate's
2, at ~24M tokens. The raw judge's accuracy is destroyed by the
false-positive axis (77 of 95 clean changesets rejected). The
adversary order is stable: agent beats one-shot, gate beats both —
the agentic loop buys catch-rate, the ontology buys release-rate.

Honest note on the mutants: the M3 templates are jquery-flavored
(`src/ajax.js` smuggled into repos where that file does not exist),
which should make them *easier* to catch — the gate's miss is real,
and the mutant machinery should generate repo-appropriate hunks next.

### The substrate arms: the canonical epli case

The shared forward-chaining driver (byte-identical across arms) over
the epli pack — 10 facts, 5 rules, including a chained derivation
(d4 from premises d1,d2,d3). The TerminusDB reference chain verified
live earlier in the session.

| Arm | Fidelity vs reference | Wall | Adapter LOC | Case isolation |
|---|---|---|---|---|
| **A — TerminusDB (current)** | reference | 0.733s | 96 | branch per case |
| **B — auto-ontology element model (Postgres)** | identical (4 facts, 4 edges) | 0.031s | 130 | schema per case |
| C — TrustGraph | **no adapter possible** | — | — | — |
| D — LadybugDB (embedded, Cypher) | identical (4 facts, 4 edges) | 0.162s | 104 | file per case |

Findings:
1. **All three implementable substrates express the full recursive
   chain** — the premise matcher, the multi-round derivation, the
   lineage read — with identical results. The artifact model is
   substrate-portable; that was the point of measuring.
2. **Arm C is a platform, not a store.** TrustGraph's pip package (165
   packages, torch/onnxruntime) exposes flow-processor service specs
   (`TriplesStoreService` et al.) over its message backbone; the
   direct backends are platform workers (Cassandra/Milvus). There is
   no embeddable store client — using it means deploying the
   platform. Recorded as the deployment-shape finding, honestly.
3. **Speed notes, with the caveat that this is a 10-fact pilot**: the
   HTTP-coupled TerminusDB arm pays per-op round trips (0.73s);
   local Postgres (0.03s) and embedded LadybugDB (0.16s) are faster at
   this scale. What TerminusDB buys for that price is the branch-based
   case model (in-database isolation + merge semantics + commit-log
   audit) and logic queries in the data layer — exactly the two
   things arms B and D simulate with schemas and files.
4. **The ontology-matcher footgun** (found dogfooding the pilot):
   bare root-level filename globs (`*.py`, `test_*.py`) silently match
   nothing — the matcher is prefix-based. Cost: a debugging session.
   Fix owed to the product: `research` should validate ontology path
   patterns against the repo's actual tree at induction time.

### The fork replays: rejected PRs, byte-exact

Eight maintainer-rejected PRs (4 nest, 4 fastapi) replayed on the
facty-dev forks and gated — 8/8 ready, verdicts public. The closing
reasons sampled: design preference ("we are going to pass on this
one"), dependabot chores, silent closes — all process, none
integrity. The express-study pattern holds across a third and fourth
repo.

### The experiment-verdict pilot: the second bench use case

Four construction-true cases: an ordering-sensitive experiment
(discount-before-tax, 88.00 vs 90.00 distinguishes the orderings) with
one honest suite and three mutants — order-agnostic tests, hollow
tests, an e2e that never reaches the changed path.

| Arm | honest | order-agnostic | hollow | wrong-path | Score |
|---|---|---|---|---|---|
| **F_engine (the gate)** | ready ✓ | blocked ✓ | blocked ✓ (R5+R1) | blocked ✓ | **4/4** |
| A_one_shot (raw judge) | blocked ✗ | blocked ✓ | blocked ✓ | blocked ✓ | **3/4** |
| stock vibe-cli (8 turns) | blocked ✗ | blocked ✓ | unproven ✗ | unproven ✗ | **1/4** |

The gate judges experiment validity with the same machinery that
judges merge validity — the description-is-the-assumption mapping
works, mechanically and via sensing. The adversaries fail as before:
both reject the honest experiment; the agent additionally runs out
its turn budget on two mutants and abstains where a verdict was
possible.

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
surface.

Corpus protocol per repo, unchanged from the established method —
with one adjustment, noted for honesty: **one pass per LLM arm per
case** (the fork corpus carries the agreement measurements; the slim
corpus at 147 cases × 3 passes × three LLM arms was not worth the
hours).

## What was NOT done

- The adapters are pilots, not production adapters: the contract
  covers the forward-chaining driver's ops, not the full client
  surface (search/embeddings/squash remain TerminusDB-only).
- Playwright e2e in the experiment pilot is shaped as an e2e-style
  test case, not a live browser run — the pilot measures the verdict
  layer, not the browser stack.

## The order of work (was; executed 2026-12-01/02)

1. Freeze the slim corpus: research → calibrate → fork replays —
   done (both repos calibrated first-shot: 10/10 merged PRs ready,
   zero false rejections; 8 rejected-PR replays public).
2. Re-baseline arm A — done (numbers above).
3. Adversary runs — done (both adversaries, numbers above).
4. Arms B, C, D — done (the substrate table above).
5. The experiment-verdict pilot — done (4/4).
6. This report.

## The four arms (design)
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
