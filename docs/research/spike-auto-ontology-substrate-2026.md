# Spike: auto-ontology as the substrate for PR auto-merge

**Question.** Can facty's PR auto-merge use case (research → calibrate → gate
on changesets) run on NVIDIA auto-ontology's substrate — its ontology
element model, Postgres storage, and MCP/API surface — by layering on a
repository "connector", within one session?

**Result.** Answered. The literal migration is a poor fit, and the reason is
structural, not a matter of effort: every extension point in auto-ontology
is hard-typed to SQL data analytics. What the popularity actually offers
is reachable without the substrate migration.

## Findings

1. **The connector seam is an `SQLDatabase` ABC, not a generic source
   interface.** A connector must implement `execute(sql)`,
   `get_tables()`, `get_columns()`, `get_views()`, `get_pks()`,
   `get_fks()`, `get_queries(hours)` (database query-history logs), and
   a `dialect` property. The contract's own docstring: "expressed
   entirely in terms of DataFrames with named columns… the ingestion
   pipeline feeds them straight into pandas." A git repository has no
   tables, columns, primary keys, foreign keys, query logs, or dialect.
   A repo "connector" means fabricating a fake SQL schema over files and
   embedding a query engine behind `execute()` — at which point the
   ingestion's actual work (FK-candidate inference between tables,
   value profiling via SQL, metric SQL attributes from query history)
   produces artifacts that are all wrong for code.

2. **The answer agent is a fixed text-to-SQL loop** (`retrieve`,
   `run_sql`, `submit`, with catalog checks before execution). The PR
   gate's questions — does the description match the diff, are the
   added tests real, is the changeset well-formed — are not
   text-to-SQL questions. Running the gate means bypassing their agent
   entirely.

3. **The MCP surface is thin, read-only, and closed**: `check_readiness`,
   `check_answerable`, `ask_question`, `retrieve`-family reads over the
   public API. It is a curated surface for agent harnesses to consume
   analytics answers, not an extension point for adding verdict tools.
   Adding one means forking their backend.

4. **What the substrate would actually contribute** to the PR use case:
   Postgres persistence (facty has TerminusDB — and the gate needs no
   database at all, verified earlier this session), their Next.js UI
   (facty just rebuilt its own), the Docker Compose posture (worth
   copying, already noted), and their audience. Everything that makes
   auto-ontology *auto-ontology* — semantic compilation for SQL, the
   six-question element model (Concept/Mapping/Relationship/Metric/
   Lineage/Certification) — would be dead weight in a changeset-verdict
   product.

5. **Popularity transfers through use-case fit and category waves, not
   through sharing a substrate.** Their 18k stars are data/SQL people;
   the PR-auto-merge buyer is a platform/devtools person. The wave
   that helps facty is "ontology as the reliability layer for agents"
   (the landscape note's category-validation point), and that wave is
   already lifting every product in the space, substrate
   notwithstanding.

## Evidence

The connector contract, verbatim from `auto_ontology/connectors/base.py`
(spike clone at 2026-11-30):

```
def execute(self, sql: str, parameters=None) -> pd.DataFrame: ...
def get_tables(self) -> pd.DataFrame: ...
def get_columns(self) -> pd.DataFrame: ...
def get_queries(self, hours: int = 24) -> pd.DataFrame: ...
def get_views(self) -> pd.DataFrame: ...
def get_pks(self) -> pd.DataFrame: ...
def get_fks(self) -> pd.DataFrame: ...
def dialect(self) -> str: ...
```

The answer worker (`auto_ontology/server/chat/worker.py`) wires fixed
`data_retriever`/`semantic_retriever` singletons and a single
question queue; the MCP package exposes two tool families
(`ask_question` in `chat.py`, `check_readiness` in `readiness.py`)
calling the same public API.

## Implications for the plan

- Do not migrate the gate onto auto-ontology's substrate. The build
  estimate for the literal path is not "layer on what we need" — it is
  "replace the brain, keep the Compose file": a fake SQL connector
  (days, permanently fragile), a bypassed ingestion pipeline, a
  bypassed answer agent, and a forked backend for verdict semantics.
- The popularity rides that ARE available, in cost order:
  1. **MCP side-by-side interop** — facty already ships an MCP server
     (ADR-0010 §4, one tool per serve op). In any harness that runs
     auto-ontology's MCP, facty's can sit beside it: ask data
     questions there, get merge verdicts here. A joint demo is cheap
     and honest.
  2. **The category wave** — auto-ontology at 18k stars validates the
     ontology-as-trust-layer thesis; the landscape note already
     records this as validation, which is exactly how to use it in
     facty's own pitch ("the same architecture NVIDIA ships for data,
     proven for changesets").
  3. **The GitHub Action** (the roadmap item) — the actual adoption
     lever for the PR use case, orthogonal to auto-ontology.
- The boring-posture borrowings already stand: Compose clarity,
  one-command quickstart, Postgres-where-it's-operations. None require
  their code.

## What was NOT explored

- ~~A local boot of their stack~~ **Explored after the initial notes (a
  follow-up pass, so the tires could be kicked): the full compose stack
  runs on Mistral as the model backend, with two small compatibility
  patches, both kept locally in the spike clone
  (`~/code/auto-ontology`, never upstreamed or shipped):**
  1. Their embedding client sends NVIDIA-NIM payload extras
     (`input_type`, `truncate`, `modality`) via `extra_body`; Mistral's
     strict OpenAI-shape `/v1/embeddings` rejects them with 422
     `extra_forbidden` → 0 rows reach pgvector. Patch: send the extras
     only to NVIDIA hosts (mistral-embed is symmetric, so nothing is
     lost). Live result: 640/640 rows embedded.
  2. The pgvector tables are provisioned at the NVIDIA embedder's
     2048 dimensions; mistral-embed emits 1024 → every insert fails
     with `expected 2048 dimensions, not 1024`. Patch: the vector
     width follows `VDB_VECTOR_SIZE` (1024 for mistral-embed). Live
     result: both vdb tables recreated at halfvec(1024).
  With those, the WWI demo seeds and the semantic compilation runs to
  green on GLM 5.3 through Mistral: 51 tables, 589 columns ingested,
  640 embeddings, 51 terms drafted, `last_success_at` set. One
  advisory worth recording: LangChain warns that GLM 5.3 "is not known
  to support structured output" — in practice compilation completed
  anyway, with occasional 120s LLM timeouts retried transparently.
  This does not change the fit verdict: the substrate booted fine on
  Mistral, and the extension points are still SQL-shaped.
- An Ossie-YAML import of a repo ontology into their element model —
  possible in principle (concepts with mappings), but it lands the
  repo knowledge in a system whose only consumer is a text-to-SQL
  agent; nothing to gain over facty's own committed ontology file.
- Their frontend code in detail (UI inspiration was covered by the
  landscape note; nothing further was needed for the fit question).

## Recommendation

Close the branch with a clear no on the substrate migration, keep the
two cheap rides (MCP side-by-side demo when one is worth making; the
category-validation citation in the pitch), and spend the effort on
the actual adoption lever: the container GitHub Action plus
`facty adopt` from the roadmap.
