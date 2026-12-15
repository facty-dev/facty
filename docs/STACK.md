# The stack, layer by layer

**Date:** 2026-12-15 · **Status:** reading map over the accepted ADRs, and the global
feature map of the reasoning system. It adds no decision of its own and consolidates
none: [adr/README.md](adr/README.md) says why that pass stays unscheduled while the
stack is still moving. Where this page and an ADR disagree, the ADR is right and this
page is a bug.

**Companions:** [REASONING-SYSTEM.md](REASONING-SYSTEM.md) is the design (domain model,
schemas, engine, invariants); [ARCHITECTURE.md](ARCHITECTURE.md) is what the binary is
today; [adr/README.md](adr/README.md) is how the records evolve;
[research/rust-vs-go-breakdown-2026-12-14.md](research/rust-vs-go-breakdown-2026-12-14.md)
is the ecosystem comparison this page refuses to re-argue.

If the Rust implementation is a proof of concept, a cleanroom re-implementation needs to
know two things: what it has to reproduce, and what it may choose freely. Two columns
answer them: **verdict** (is this an invariant, a contract, or a pick) and **state**
(is it built here, partial, or designed and not built).

## How to read the columns

| Verdict | Means |
|---|---|
| **invariant** | The property is the system. A port that does not have it is a different system, whatever the language. |
| **contract** | The *role* is invariant; the component filling it is not. A port must produce the same guarantees from something. |
| **pick** | This ecosystem's choice. Swap it and re-read the contract beside it. |

A **pick** is a real decision. The ADR chose it for reasons local to this tree, and a
port can replace it without touching what the system is. An **invariant** cannot be
traded for convenience, whatever survives the port.

| State | Means |
|---|---|
| **built** | Working, with a test or a command that proves it. |
| **partial** | Working for part of its scope, and the row says which part. |
| **designed** | Decided and specified, with no code behind it. A port may build it first and be ahead. |

## The shape, in one sentence

A deterministic verifier that reasons over typed artifacts and a layered ontology,
wrapped in a probabilistic sensing layer that reads text but never decides, with git as
the system of record, Postgres as the operator's view of it, one client for every model
call, one registry driving every surface, and an executor that performs an order only
when a policy licenses it.

# The feature map

Eleven groups, in the order the argument runs: what the rule engine does, what judges
it, what feeds it, what a person steers, what the operator touches, and what acts.

## A. The reasoning core

The engine is the deterministic half. It reads a pack (rules, constraints, hypotheses)
and a set of facts, and produces entailments, a ranked hypothesis set, questions, and a
verdict.

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **Artifacts** | Typed documents: `Fact`, `Rule`, `Constraint`, `Hypothesis`, `Question`, `Derivation`, `Ranking`, `Decision`, `Order`. Absent means nobody stated it; `title` and `description` on every record; ids from an identity tuple alone; time passed in rather than read | `facty-model` holds the reasoning artifacts with derived JSON Schema and a decode test each; `Decision` and the order live in `facty-gate`, one layer up | **built** | **invariant** (shape), **pick** (the encode/decode library) |
| **Forward chaining** | Match every rule whose `when` is satisfied, fire its `then`, repeat to a fixpoint over triples only, so it terminates | `facty-engine::forward_chain`, agenda over facts, derivations recorded as lineage edges | **built** | **invariant** |
| **Constraints** | Prune hypotheses from evidence rather than from similarity: `eliminate` removes one, `support` accumulates weight, both over the same condition vocabulary as rules | `facty-engine::apply_constraints`, `Constraint {type, hypothesis, when, reason}`; a pruned hypothesis records `pruned_by` | **built** | **invariant** (evidence retires a hypothesis, resemblance never does) |
| **Hypotheses and ranking** | Rank survivors by proven claims, support and prior, each score component recorded so a reader can see which part carried it | `facty-engine::rank`, `Ranking {hypothesis, status, score, claims_proven, support, prior}`, weights `W_CLAIMS`/`W_SUPPORT`/`W_PRIOR` | **built** | **invariant** (ranking is arithmetic on stated inputs), **pick** (the weights) |
| **Backward chaining** | Read the same rule set from its conclusions: `why` answers, "what would prove this", and the questions a claim cannot answer | ADR-0028's `backward` mode. Today the proof direction is `claims_proven` inside ranking, plus `facty why` and `facty diagnose` over the trace; a general backward query is not built | **partial** | **invariant** (one matcher, two directions), **pick** (how far it has got) |
| **Closure** | The derived set as a materialised view, so a question about what is entailed is a read | ADR-0028's third mode. Entailments are recomputed rather than closed today | **designed** | **contract** |
| **Questions** | A claim whose falsifier nobody evaluated becomes a `Question` with a lifecycle: `open → asked`, then `answered`, `declined`, `superseded` or `expired` | `facty-gate::questions`, `facty-store::questions`, `facty inbox` / `answer` / `decline` | **built** | **invariant** (unproven is a refusal to pretend, and it names what would settle it) |
| **The verdict** | `ready`, `blocked` or `unproven`, derived from findings rather than passed in; a pass never coexists with a fired falsifier | `facty-gate::decide`, `Decision` | **built** | **invariant** |
| **The judgement document** | Ten named sections, each answering a question a reader arrives with, an empty one saying it is empty | `facty-gate::judgment`, `Decision::sections()`, three renderings: PR comment, CLI, dashboard card (ADR-0035) | **built** | **invariant** |
| **Identity and labels** | An id depends only on its identity tuple; a label is minted once and frozen; allocation is a lookup, never a suffix | ADR-0032, `facty-model` ids, `GOAL-1`/`OPP-3`/`EXP-7` labels, 96-bit hashes where an id must be opaque | **built** | **invariant** |

## B. Judgement and evidence

The engine establishes findings. This layer decides what they oblige, and how much each
kind of evidence is worth.

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **Claims and falsifiers** | A judgement names its claims as data, says what would falsify each, evaluates them in one pass, and reports the survivors. A falsifier nobody evaluated is `unproven` | ADR-0024, `facty-gate` claims, `Finding {fact, claim, statement, kind, source}` | **built** | **invariant** |
| **Evidence classes** | Five classes with declared weights; only `direct` may eliminate; a discount for age or a single source | ADR-0034, `judgment::Class`, `Credibility` rows per source | **built** | **contract** (the classes), **pick** (the weights) |
| **Preponderance** | A weight orders survivors and never retires one; a close split is stated rather than hidden | `judgment`, `Class::weight`, `Class::may_eliminate` | **built** | **invariant** |
| **Dispositions** | A finding's *kind* decides what follows, so a new rule cannot add a blocker; a repository may move `soft` and `richness`, never `hard` | `Kind`, `Disposition`, `DispositionPolicy`, `Ontology::dispositions` | **built** | **invariant** |
| **Numbers and reference classes** | A number enters the verdict only as `observed` (with a sample), `derived` or a count; model output is categorical; a fact carrying both is rejected | ADR-0031, `Ontology::problems()`, `prior::validate` | **partial**: `Hypothesis.prior` is still a bare number in the model, which ADR-0031 has not reached | **invariant** |
| **Retrieval as a prior** | A resemblance enters as a rate with a sample, at index-build time; a rule comparing a similarity is refused; the case is excluded from its own neighbours; a replay reproduces the pinned set | `facty-gate::prior` judges, `services::retrieval` queries `pgvector` (`<=>`), pins by subject‖model‖snapshot‖k | **built** | **invariant** (the refusals), **contract** (a neighbour store), **pick** (`pgvector`) |
| **The reason registry** | One place with the four words every check needs: slug, title, condition, falsifier, remedy. A check the gate writes without an entry is a bug | `facty-gate::reasons`, census test over every check name | **built** | **invariant** (machine codes never reach a person as the primary name) |

## C. The ontology and the packs

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **Layers and provenance** | Every claim about a repository says who read it, where, and whether anyone accepted it; layers resolve in authority order; a proposed layer explains and never decides | ADR-0030, `Ontology::Layer`, `resolved()`, `problems()` | **built** | **invariant** |
| **The ratchet** | A sensed layer is proposed, then committed by a person; the engine never promotes itself, and a proposed layer explains without deciding | `facty ontology extend` proposes, `facty ontology ratify` records who put a layer in force, `facty ontology scope` proposes what an exemption covers, `/ontology` shows the stack | **built**: propose and ratify; the calibration between them is a person's judgement | **invariant** |
| **Priors, exemptions, measures** | Habits with a rate and a sample; exemptions with a scope and a source, which explain and never decide; a threshold names its analyser and version | `Ontology {priors, exemptions, measures}`, `problems()` rejects a rate without a sample | **built** | **invariant** |
| **The authority hierarchy** | constitution → legislation (a pack) → regulation (the repository's own layers) → policy (exemptions, local weights). A lower layer contradicting a higher one is refused at load | §3.1 of the design; `resolved()`, `order::Authority`, `PACK_LICENCE` | **built** | **invariant** |
| **Packs** | A domain is signed data: rules, constraints, hypotheses, ontology, fixtures. One artifact, three roles: knowledge pack, a case's starting pack, a demo | `facty-bundle`: Ed25519 over a canonical digest, keys in `~/.facty/keys`, `bundles/`, `demos/` | **built** | **invariant** (signed, self-contained), **pick** (Ed25519 and this digest) |
| **Pack kinds and acceptance** | One manifest serves three roles: a knowledge pack, a case's starting pack, and a demo. A `kind` field separates an ontology pack (`ontology`) from a domain pack (`domain`). Every signed bundle replays to its expected verdict | `Bundle.kind`, `bundles/`, `./facty selftest`, `facty cases`, `facty bundle verify` | **built** | **invariant** (a capability claim is a replayable artifact) |
| **Authoring** | Bootstrap or repair a pack: propose → schema gate → replay → repeat, with the pack factory's role prompts | `facty-author`, `facty author`, `facty calibrate` over a labelled corpus | **built** | **contract** (a pack loop), **pick** (the tooling) |

## D. The senses

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **Sensors** | Measurement is counted, never inferred: a fact names its tool and version, carries confidence 1.0, is repo-relative and carries no timestamp, so two runs agree byte for byte | `facty-gate::pmat`, `facty senses pmat`, a `sensor-census` fact per run | **built** | **contract** (an analyser that counts), **pick** (`pmat`; `rust-code-analysis` or `codemetrics` elsewhere) |
| **The one model client** | Every reading of ambiguous text goes through one client: cache keyed by backend, provider, model and prompt; every paid call in a ledger; a miss without `--live` is `unproven`; spend is declared per operation | `facty-gate::sense`, `ureq`, `.facty/claims`, `llm-calls.jsonl`, an 8k→64k budget ladder | **built** | **invariant** (one client, cached, logged, bounded), **pick** (`ureq`, this provider) |
| **Embeddings** | A vector is a model call like any other: cached, logged, and a gap reported rather than filled inside a build | `SenseCache::vector`, `cargo xtask serve embed` | **built** | **invariant** (a miss is a gap), **pick** (the model, the 1024 width) |
| **Proposals** | The model proposes slices or a scope; the tree or the validator judges; a refusal is asked once more with the reason, then refused | `facty-gate::propose`, `strategy propose-slices`, `ontology scope`, `ost_propose_slices` | **built** | **invariant** (the engine is the judge; the model only offers), **pick** (the prompt) |

## E. The index

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **Symbols, imports, tests** | Structure as facts at symbol level: `defines`, `span`, `imports`, `uses`, `test`, so "is this tested" is a query and not an opinion | `facty-gate::index` over `syn` + `proc-macro2`, `facty index` | **partial**: Rust only, by decision | **contract** (a code index), **pick** (`syn`; this is the crate that constrains the product) |
| **Hydration** | Text, symbols and edges arrive together; full hydration on first install, incremental afterwards | `index::key`, `Cache` under `.facty/index`, `hydrate`, `incremental` | **built** | **invariant** (`incremental(base, Δ) == full(new)`) |
| **The census** | How much of the tree was read, recorded as a fact, so a rule can tell "measured and clean" from "not measured" | `Index::with_census`, `partial-index` and `no-suite` findings | **built** | **invariant** (an absence claim needs coverage first) |
| **Richness rules** | Whether the evidence can carry a claim at all, before any claim about the change | `rules::findings`, richness findings | **built** | **invariant** |
| **Blast radius and reachability** | A changed symbol, the tests that reach it through an import edge, and a change too wide to review on its own | `untested-change`, `blast-radius`, `touched_lines` | **built** | **contract** |

## F. Intent: the tree and the interview

The intent layer is what a person steers. It is an artifact, so it is checkable, and the
same machinery judges it one level up.

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **The tree** | One committed document: the outcome, the problems in the way, the bets, and the slices that test them. A problem with no evidence reads `unproven`; the invariants are between nodes, so it is one file | `strategy/tree.json`, `facty-model::ost`, `StrategyStore`, `facty strategy tree` | **built** | **invariant** (intent is an artifact), **pick** (the file) |
| **The ladder** | A slice is a spike, a proof of principle, a proof of concept or an MVP, defined by what judges it | `Stage`, `tree.stage()`, the rail on `/strategy` | **built** | **invariant** (the vocabulary means one thing) |
| **Rules about the tree** | Rules that judge a slice's coherence: a bet naming no problem, a slice with no signal, a problem stated twice. The same engine, one level up | §4.9 of the design. `tree.problems()` validates the invariants between nodes; the engine reasoning over the tree as facts is not built | **partial** | **invariant** |
| **The interview, as slots** | Ask what is unstated, one slot at a time, then stop. Two kinds: `ost` (the tree) and `ontology` (the shape, runner, measures). Every question names the operation that writes it, so a harness conducts both without a document | `facty-gate::interview` (`Question`, `known`, `first_unanswered`, `Answers`, `ANSWER_WITH`), `facty interview --next`, `--answer`, `--guide`; a test holds the table to `facty ops` | **built** | **invariant** (the chain decides what to ask, not a template) |
| **The interview, as screens** | The same chain walked as pages: widen, then choose, at each layer; every answer written through the domain model, so an abandoned interview leaves a valid tree | `facty-serve::interview`, `/strategy/interview/*`, thirteen routes | **built** | **pick** (the surface), **invariant** (state in the URL, not a session) |
| **Proposals into intent** | A bet's candidate slices are proposed, judged by the tree, and kept as a draft until a person accepts one | `ost_propose_slices`, `.facty/proposals/`, the dashboard job | **built** | **invariant** (a draft is not a node) |
| **Evidence** | Evidence attaches to any node, carrying a kind, a reference, a note and a confidence; a pull request is one kind, and an unreviewed one is shown as unreviewed | `OstTree::attach_evidence`, `EvidenceKind`, `/strategy` rows | **built** | **invariant** |

## G. The slice lifecycle

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **Phases** | Seven states from `proposed` to `retired`, each read from an artifact rather than set | `facty-store::phase`, `Phase::of` | **built** | **invariant** (the state is derived) |
| **The spec** | What the slice entails in this repository: the files, the tests, the contract test a port must write | `facty strategy spec <EXP-n>`, `facty-gate::slices` | **built** | **contract** |
| **The run loop** | Work a slice: a worktree, a harness, attempts, tests then the gate, a commit on a branch, a decision, never a merge. `--print-prompt` shows the brief before a worktree exists, so a person can judge a slice's statement before spending an agent on it | `facty run`, `scripts/vibe-harness.sh`, `process::run_bounded` (45 min attempt, 20 min test), `run::prepare` + `describe` | **built** | **invariant** (a run cannot merge), **pick** (the harness, the timeouts) |
| **Evaluation** | Read the pass signal and record the outcome, which moves the slice to `measured` | `facty strategy experiment-evaluate`, `evaluate` | **built** | **invariant** (a bet has an answer or it is still open) |
| **The run spectrum** | `frozen`, `assisted`, `exploratory`: how much of the verdict path is mechanical, with an exploratory verdict labelled non-authoritative | ADR-0013. The gate is `frozen` in practice; the spectrum is not a switch | **designed** | **invariant** (a verdict says how it was reached) |

## H. The stores

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **Git as record** | The artifact is the truth: a document a person can diff, a branch per case, a worktree per run | `facty-store`, `facty-git` (subprocess `git`), `case`/`store`/`target` commands | **built** | **invariant** (auditable text), **contract** (a versioned store), **pick** (git) |
| **The projection** | A relational view that never becomes the truth: every row resolves to an artifact, a stale projection says so, the app owns the schema | Postgres 17, `facty-serve/database/migrations`, `hstore` for open slot maps, `ltree` for tree paths, `jsonb` for whole documents, `vector` for retrieval | **built** | **contract**, **pick** (Postgres and each extension) |
| **The audit trail** | One line per recorded agent run, append-only, never hand-edited | `.agentic/audit.jsonl`, `cargo xtask audit trail` | **built** | **invariant** (append-only) |
| **Turns** | The record of one step of a pipeline: op, mode, surface, input commit, choice, output commit, so a turn replays | AGENTS.md's artifact model, ADR-0010 §3. No `Turn` type exists yet | **designed** | **invariant** (replay is a record, not a re-run) |
| **Codegen projections** | One schema, three projections: JSON files today, JSONB rows, generated TS or Datalog | Only the JSON projection and one `jsonb` column exist | **designed** | **contract** |

## I. The surfaces

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **The ops registry** | One operation declared once: name, summary, parameters, CLI path, whether a model may call it, whether it spends. The CLI and MCP both dispatch from it | `facty-cli::ops`, `facty ops`, `tests/ops_parity` | **built** | **invariant** |
| **The CLI** | The primary surface: every operation, and the ones a model may not call, kept off MCP by policy | `facty-cli`, `clap` | **built** | **invariant** (the CLI is the complete surface), **pick** (the parser) |
| **MCP** | The model-facing surface: `tools/list` and `tools/call` over stdio, with a per-session cap on spending calls | `facty mcp`, JSON-RPC on stdio | **built** | **invariant** (the merge verb stays off the list), **pick** (the transport) |
| **The dashboard** | Server-rendered pages that read artifacts through the same types the gate judges with; no request handler calls a model | `facty-serve` on `laravel-rust`: `/`, `/reviews`, `/reviews/{key}/{n}`, `/inbox`, `/policy`, `/ontology`, `/strategy`, `/strategy/map`, `/strategy/brief`, `/strategy/slices/{id}`, `/strategy/interview/*` | **built** | **pick** (entirely; the layer most worth swapping) |
| **Jobs** | Work that would block a page: proposing slices, drafts written to disk, read back later | `facty-serve::jobs`, a blocking thread per job, `.facty/proposals/` | **built** | **invariant** (a page never waits on a provider) |
| **The harness** | The model's tool loop lives outside the binary: it calls operations and reads structured results | `facty mcp` + Vibe CLI in a worktree + `.vibe/hooks.toml` | **built** | **contract** (a tool-loop boundary), **pick** (which harness) |
| **Hooks** | A long run kept grounded every turn: a denied edit, the gate over the cumulative diff, the slice re-stated, the stack injected at session start | `facty hook`, `.vibe/hooks.toml`, `scripts/vibe-guard.sh` | **built** | **pick** |

## J. Acting on a verdict

| Part | What it does | Realization | State | Verdict |
|---|---|---|---|---|
| **The order** | A verdict derives licensed actions: verb, target, params, reason, licence, idempotency key. Nothing is performed in the derivation | `facty-gate::order`, `OrderElement`, ADR-0036 | **built** | **invariant** |
| **The executor** | Performs one element at a time, records each outcome in `order.jsonl`, skips what an earlier run did, reports per element, one failure never retracts another | `order::execute`, `facty-cli::act` | **built** | **invariant** (derive ≠ perform; idempotent by key) |
| **The forge** | The one place a network call changes something outside: comment, label, merge, close, ready/draft, approve, request changes | `facty-forge` over GitHub REST | **built** | **contract**, **pick** (the client, the forge) |
| **The licence cap** | A pack may license a comment and never a merge; a merge needs a policy that names a person; the default is fail-closed | `order::authority_for`, `.facty/auto-merge.json`, `/policy` | **built** | **invariant** (a pack cannot promote itself) |
| **Calibration** | The three numbers, published with gaps named: misses on a corpus, false rejections on merged work, attention per merge; and each evidence class measured beside its declared weight | `facty calibrate-prs --report`, `Calibration` | **built** | **invariant** (a number nobody measured is written as a gap) |

## K. Cross-cutting constraints

These are not features. A port that drops one of them has a different product.

| Constraint | How it is kept | State |
|---|---|---|
| **Determinism** | no clock, socket or randomness in the engine; a total order on the agenda; `tests/purity.rs` fails the build | **built** |
| **Time is data** | mechanical facts carry no timestamp; a surface stamps the envelope, never the decision | **built** |
| **Spend is visible** | every model call logged; an operation declares it; a per-session cap on MCP | **built** |
| **Secrets stay out** | keys in `~/.facty/keys`, `MISTRAL_API_KEY` from the environment or `~/.vibe/.env`, never a fixture | **built** |
| **Egress is an allow-list** | nothing leaves except model calls; no web-search tooling in the tree | **partial**: the rule holds, the VM allow-list has no image |
| **Isolation** | a run touches only its worktree, with a hook denying destructive commands | **partial**: Vibe's permission model plus a guard script; the SmolVM image was deleted with the Python tree (ADR-0005) |

# The readings

## The dependency sheet

Everything external, with the one question that matters for a port: is this load-bearing
or incidental?

| Dependency | Used for | Verdict |
|---|---|---|
| **Rust + cargo** | the workspace, the binary, the tests | **pick**. `facty-model`'s JSON Schema is the portable part; the crate graph is not |
| **serde / serde_json / schemars** | the artifact model, the schema gate | **pick**, cheap to replace: the contract is a schema the types derive from |
| **syn + proc-macro2** | the Rust index | **pick**. It restricts what the product can read: `syn` is why the index sees one language. A port needs its own parser |
| **ed25519-dalek + pkcs8 + base64 + sha2** | pack signing | **pick**; the invariant is ed25519 over a canonical digest, with keys outside the tree |
| **ureq** | the one model client and the forge client | **pick**; the invariant is one HTTP client with a cache and a ledger |
| **clap** | argument parsing | **pick** |
| **jiff** | timestamps where a surface needs a clock | **pick**; the engine may not have one |
| **anyhow / thiserror** | error plumbing | **pick** |
| **insta** | decision snapshots | **pick**; the invariant is that a verdict's bytes are pinned by a test |
| **laravel-rust** | the dashboard, its migrations, its console commands | **pick**, and knowingly early-adopter territory: `0.3`, migrations hand-checked. `laravel-go` is its nearest sibling |
| **Postgres 17** | the projection | **pick**. It carries weight: `hstore`, `ltree`, recursive CTEs and `vector` cover the graph the design once wanted a separate database for |
| **`pgvector`** | retrieval | **pick**; built from source here because the Homebrew bottle tracks 18/19 |
| **git** | system of record | **pick**; the invariant is auditable, diffable, branchable artifacts |
| **pmat** | complexity and self-admitted debt | **pick**; an analyser with a named version is the contract |
| **Mistral API** | sensing, proposals, embeddings | **pick**, and a policy question: AGENTS.md wants open weights first and provider choice in config. `sense.rs` still posts to one endpoint |
| **GitHub REST** | the forge | **pick**; `facty-forge` is a hand-rolled client over `ureq` |
| **Vibe CLI** | the harness that works a slice | **pick**; the boundary is MCP plus hooks, and other harnesses can implement it |
| **SmolVM** | isolation for pack-factory runs | **pick**, and **not built**: no image in the tree today |

## The three seams that make this portable

Most of the stack is swappable because three boundaries were drawn early and held.

**The schema is the contract and the structs are one reader of it.** `facty-model`
derives JSON Schema, and the drift test compares the database tables against that schema.
A port can write its own types in any language and read the same files.

**A pack is data, so the engine holds an interpreter.** A pack carries rules, constraints,
hypotheses and the ontology, signed, which means a domain is deepened by writing documents.
That is why a second implementation is a re-implementation rather than a fork: the content
worth preserving lives in the packs, and the engine only has to read them the same way.

**The engine boundary is pure, and a test fails the build when it stops being pure.**
No clock, no socket, no randomness. Whatever language owns the engine, replayability
depends on that boundary alone.

Where Rust is genuinely load-bearing today: `syn` for the index, and nothing else
structural. That is one crate in one stage of twelve, and the index is the layer with a
named replacement in every other ecosystem.

## What a cleanroom port must reproduce

The acceptance list, phrased as behaviour rather than code. Each item names where this
tree proves it.

1. **Replay is byte-identical.** Same artifacts, same verdict, no network. `crates/facty-engine/tests/purity.rs`, `./facty selftest`.
2. **Absence is not zero.** An absent field means nobody stated it, and every artifact has a decode test. `crates/facty-model`.
3. **Only a fired falsifier eliminates.** Constraints prune from evidence; numbers order questions; a rule that discards on a score is refused. `facty-engine::apply_constraints`, `facty-gate::judgment`, `prior::validate`.
4. **A number names its reference class.** A rate carries a sample and a source, or it is not a number. `Ontology::problems()`, ADR-0031.
5. **One operation is declared once.** The CLI, MCP and the dashboard cannot disagree about what an operation is. `crates/facty-cli/src/ops.rs`, `tests/ops_parity.rs`.
6. **Spend is visible and bounded.** Every model call is logged; an operation declares whether it spends. `sense.rs`, `facty ops`.
7. **A pack cannot license a merge.** A comment is a pack's to license; a merge needs a policy that names a person. `facty-gate::order::authority_for`.
8. **Deriving an order is not performing it.** The executor records per element and is idempotent by key. `facty-gate::order::execute`, `order.jsonl`.
9. **A stale projection says so.** Every page that reads rows can tell a fresh projection from a behind one. `services::projection`, `/reviews`.
10. **Settledness is recorded, never assumed.** An unsettled work product may inform retrieval and may not label a neighbour. `facty_gate::prior`, `retrieval::ingest`.
11. **The verdict reads as a judgment.** Ten named sections, each answering a question, an empty one saying it is empty. `facty-gate::judgment`, ADR-0035.
12. **Time is passed in.** The engine fails a test if it grows a clock, and a mechanical fact carries no timestamp, so two runs over one tree are identical. `purity.rs`, `facty senses`.
13. **A question is answered, not guessed.** A claim nobody could evaluate is `unproven` with a question attached, and an answer becomes a fact with a person's name on it. `facty-gate::questions`, `facty answer`.
14. **The interview asks what is unstated.** The chain of slots decides the next question, and an abandoned interview leaves a valid artifact. `facty-gate::interview`, `facty interview --next`.
15. **Intent is an artifact.** The tree is one committed document whose invariants are between nodes, and it is judged by the same machinery as everything else. `strategy/tree.json`, `tree.problems()`.
16. **Every capability claim is replayable.** A signed pack plus `./facty selftest`, or a committed decision trace. No prose claim without one.

## Where a port could reasonably diverge

Naming these keeps a future comparison honest.

- **The dashboard.** ADR-0023 chose server-rendered templates on `laravel-rust` after ADR-0022's SPA and ADR-0011's Svelte were superseded. The stack-level contract is thin: pages that read artifacts through the same types, and no model call in a handler. That is a few weeks of work in any framework, and the most likely place a port does better.
- **The index.** A Go port with `rust-code-analysis` or `codemetrics` would index several languages where this tree indexes one. That changes the richness rules, not the reasoning.
- **The harness.** Vibe is one implementation of the boundary. The MCP tool list is the portable artifact.
- **Isolation.** Every version so far has had this incomplete. A port that lands a real VM image first would be ahead of this tree on the invariant it currently fails.
- **The three designed items.** Closure, the run spectrum and the `Turn` record are specified and unbuilt. A port can build them first, and it should know they are the ones still open.

## The ADR index, by stack element

| Stack element | ADRs |
|---|---|
| The core | [0003](adr/0003-detective-dss-neurosymbolic-core.md), [0024](adr/0024-a-judgement-is-claims-and-falsifiers.md), [0035](adr/0035-the-verdict-reads-as-a-judgment.md) |
| Artifacts, identity, time | [0031](adr/0031-numbers-name-their-reference-class.md), [0032](adr/0032-identity-and-labels.md), [0036](adr/0036-an-order-is-a-list-of-actions.md) |
| Packs and trust | [0006](adr/0006-bundle-trust-spine.md), [0020](adr/0020-ops-registry-product-contract-dashboard-factory-window.md) |
| Engine internals | [0010](adr/0010-backward-chaining-prove-trees.md) (backward chaining), [0027](adr/0027-datalog-facts-and-a-rete-shaped-orchestrator.md), [0028](adr/0028-engine-internals-one-matcher-three-modes.md), [0029](adr/0029-condition-vocabulary-atoms-operators-measures.md) |
| Ontology and layers | [0014](adr/0014-abductive-base-layer.md), [0030](adr/0030-ontology-layers-provenance-and-the-ratchet.md), [ONTOLOGY-LAYERS.md](ONTOLOGY-LAYERS.md) |
| Judgement and evidence | [0015](adr/0015-default-review-gate.md), [0016](adr/0016-wellformedness-pre-rule.md), [0031](adr/0031-numbers-name-their-reference-class.md), [0033](adr/0033-retrieval-is-evidence-not-confidence.md), [0034](adr/0034-preponderance-weighs-the-survivors.md) |
| Persistence | [0019](adr/0019-git-system-of-record-ladybug-query-view.md) (git as record), [0021](adr/0021-orchestration-schema-postgres.md), [0025](adr/0025-dashboard-owns-the-relational-schema.md), [0027](adr/0027-datalog-facts-and-a-rete-shaped-orchestrator.md) (replaces the graph view) |
| The model surface | [0026](adr/0026-facty-coordinates-the-model-is-a-client.md), [0008](adr/0008-sensing-side-rag-and-perf.md), [0033](adr/0033-retrieval-is-evidence-not-confidence.md) |
| Product surfaces | [0004](adr/0004-cli-primary-interface.md), [0020](adr/0020-ops-registry-product-contract-dashboard-factory-window.md), [0023](adr/0023-web-stack-laravel-rust-templates.md), [0011](adr/0011-web-ui-stack-svelte-static-build.md) and [0022](adr/0022-web-app-one-react-spa.md) (both superseded) |
| The harness and CI | [0018](adr/0018-harness-invoked-verification.md), [0005](adr/0005-cleanroom-stack-replaces-poc.md), [0013](adr/0013-run-spectrum.md), [0017](adr/0017-gate-factory-transfer-protocol.md) |
| The order and the forge | [0036](adr/0036-an-order-is-a-list-of-actions.md), [0015](adr/0015-default-review-gate.md) |
| Lifecycle | [0007](adr/0007-case-lifecycle-ingest-codemode.md), [0030](adr/0030-ontology-layers-provenance-and-the-ratchet.md) |
| Retired | [0001](adr/0001-session-execution-under-sandboxing.md), [0002](adr/0002-agent-runtime-override.md) (the gondolin session), [0009](adr/0009-terminusdb-121-upgrade-and-logged-semantic-search-in-verdict-side.md), [0010](adr/0010-triadic-runtime-parity.md) (never built), [0012](adr/0012-prolog-authoring-dialect.md) (proposed only) |

## Landmines a port must not step on

These are constraints rather than stack choices, and they look like choices until a port
removes one.

- **A second way to reach a model is a bug.** One client, one cache, one ledger. Every surface arrives there.
- **The verdict path has no model in it.** Not "should not"; a purity test fails the build.
- **A pack cannot promote itself.** Trust runs one way: pack, then policy, then constitution.
- **A rate without a sample is not a number.** It is a sentence with a decimal point.
- **The dashboard asks, and does not decide.** A page that blocks on a provider times out on the day it matters.
- **Secrets never enter the tree.** Not in a log, a fixture, a commit or a test.
