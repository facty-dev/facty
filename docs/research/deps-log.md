# Cleanroom stack — dependency docs log

Hard rule (AGENTS.md critical rule 8): read each dependency's official docs
in detail before building on it; log version + what was read + the facts that
touch our code. Search snippets don't count. Date of this log: 2026-10-29.

## TerminusDB — `terminusdb/terminusdb-server:v12` (Apache-2.0)

Docs read (2026-10-29):
- `https://terminusdb.com/llms.txt` (agent index; points at llms-full.txt and per-page `page.md`)
- `github.com/terminusdb/terminusdb-docs` (docs source; `guides/reference-guides/document-interface.md`, `cli.md`)
- `github.com/terminusdb/terminusdb-client-python` — `client/Client.py`, `woqlquery/woql_query.py`, tests (`test_Client.py`, `test_Schema.py`) — the authoritative endpoint/JSON shapes
- Server repo `src/server/routes.pl`

Facts that touch `` code:
- Docker: `docker run -p 127.0.0.1:6363:6363 -v terminusdb_storage:/app/terminusdb/storage terminusdb/terminusdb-server:v12`; default creds **admin/root**; port **6363**. → Dockerfile/compose fixed to v12 + `/app/terminusdb/storage`.
- REST descriptor: `<org>/<db>` defaults to `<org>/<db>/local/branch/main`. Document endpoint: `POST /api/document/{org}/{db}/local/branch/{branch}?author=..&message=..&graph_type=instance&create=..&raw_json=..`. → `client.py` paths fixed.
- WOQL endpoint: `POST /api/woql/{org}/{db}/local/branch/{branch}` (body = WOQL JSON; optional `commit_info` wrapper to commit query results). → `client.py` fixed.
- Schema key syntax: `"@key": {"@type": "Hash", "@fields": ["id"]}` (Hash uses `@fields`, not `@keys`). → `schema.py` confirmed correct.
- WOQL AST field names (from `woqlquery/woql_query.py`): `Triple{subject,predicate,object}`, `And{and}`, `Or{or}`, `Select{variables}`, `OrderBy{ordering:[{variable,order}]}` — **not `order_by`**, `GroupBy{group_by,grouped,group_template,query}`, `Isa{element,class}`, `Eq{left,right}`, `Not{not}`. → `woql.py` fixed (`ordering`, group_by keys).
- Server is Prolog; WOQL variables use Prolog unification; stratified negation. Reasoning = Datalog rules/constraints at query time (no ASP choice/optimization — confirmed gap, clingo stays optional).
- Git-for-data: branch/squash/rebase/clone/push/pull, `_commits` graph queryable via WOQL, time-travel via `local/commit/<id>`.

### Live-verified against terminusdb-server v12.0.9 (docker, 2026-10-29) — divergences from the docs found by doing:

- Schema install: `POST /api/schema/{org}/{db}` → HTTP 500. Correct v12 path: POST the schema
  to the **document endpoint** `/api/document/{org}/{db}/local/branch/main?graph_type=schema&author&message`.
- `create_db` needs `"schema": true` or there is no schema graph (hence the 500).
- Field types: `Array` is gone — use `{"@type":"Set","@class":"xsd:string"}` (sets are optional by nature;
  do NOT wrap a Set in Optional — Optional's `@class` must be scalar/class text). Subdocument classes
  need `@subdocument: []` AND their own `@key` (e.g. `{"@type":"Random"}`) or "Subdocument @key missing".
- Writes: POST with an existing `@key` → 400 DocumentIdAlreadyExists (even with create=false);
  PUT replaces but 404s if missing; `full_replace=true` on POST **wipes the whole graph** — do not use.
  Upsert = try PUT, on 404 fall back to POST. Generated `@id` is read-only: strip it before writing.
- Reads: `GET /api/document/...?graph_type=instance&as_list=true` returns one JSON array (default is a
  pretty-printed NDJSON-ish stream). Subdocument class references (non-@subdocument classes) come back as
  id references even with unfold — fetch by `?id=<docid>` if needed. Embedding a Fact inside an Action
  creates a real Fact node — use a separate @subdocument FactTemplate for derive blueprints.
- Branch: `POST /api/branch/{org}/{db}/local/branch/{name}` with `{"origin":"{org}/{db}/local/branch/main"}`;
  branch names cannot contain `/`. Log: `GET /api/log/{org}/{db}/local/branch/{name}`. Time-travel:
  `local/commit/{id}` works on document and woql paths.
- WOQL: body must be a **Select-topped** bare AST (bare And → 400 "Missing parameter: query";
  non-Select must be wrapped as `{"query": ...}`). Variables are objects:
  `{"@type":"NodeValue","variable":"F0"}` / `{"@type":"Value","variable":"F0id"}`, literals
  `{"@type":"Value","data":{"@type":"xsd:string","@value":"x"}}`, predicates
  `{"@type":"NodeValue","node":"subject"}`. `Isa` and `@type` triples do not parse in this build —
  discriminate Fact by binding its unique `confidence` field. Bindings: string fields come back as
  `{"@type":"xsd:string","@value":"f03"}`, node refs as plain strings.
- `/api/ok` health check works with basic auth admin:root (v12 docker default).
- Format notes from the live e2e (2026-10-29): packs are stored as native JSON-LD
  (`@type` docs, typed `valueString/valueBool/valueNum`, decimal `confidence`) —
  load = plain insert, no conversion layer. `FactTemplate` is a @subdocument
  *without* `source` so Fact can be discriminated in WOQL by `source` existence
  (Isa/@type triples don't parse; FactTemplates would otherwise match as facts).
  Runtime-opened questions are top-level `OpenQuestion` (subdocuments can't be
  inserted standalone: "InsertedSubdocumentAsDocument"). Rules/constraints are
  applied in sorted-id order — Set read-back order is not stable. Support counts
  are recomputed from scratch each run (never incremented onto the persisted
  value) so re-runs are idempotent.

## Logfire (Pydantic AI observability) — optional, `logfire` package

Docs read (2026-10-30): `pydantic.dev/docs/logfire/integrations/llms/pydanticai/`,
alternative-backends how-to. Facts: `logfire.configure()` must run **before**
`logfire.instrument_pydantic_ai()`; the SDK is standard OTel, so
`OTEL_EXPORTER_OTLP_ENDPOINT` retargets it to any self-hosted backend;
`configure(send_to_logfire=False)` keeps data off the hosted platform.
Cleanroom default: off (`FACTY_LOGFIRE=1` to enable; `hosted` for the platform) —
the VM egress allow-list has no observability endpoint. Token usage comes from
`result.usage` (a **property**, `RunUsage`, in pydantic-ai v2.63 — not callable).

## SmolVM — `smol-machines/smolvm` v1.29.0 (Apache-2.0; npm `smolmachines`, pypi `smolmachines`)

Docs read (2026-10-29):
- `github.com/smol-machines/smolvm` README + `docs/README.md` (skill-packet layout, `llms.txt`)

Facts:
- CLI: `smolvm machine run --net --image alpine -- uname -a`; persistent: `smolvm machine create --net --name dev && smolvm machine start --name dev && smolvm machine exec --name dev -- <cmd>`.
- Local OCI images without a registry: `docker save myapp | smolvm machine run --image - -- ./app`. → spike-01/README use this for the cleanroom image.
- Features: sub-second boot, elastic memory, checkpoints (`docs/incremental-checkpoints.md`), named networks, S3/R2 mounts (`-v s3://bucket:/data`).

## PydanticAI — `pydantic-ai` (2026-10; install `pydantic-ai` or `pydantic-ai-slim[mistral]`)

Docs read (2026-10-29):
- `https://ai.pydantic.dev/llms.txt` (full index), `docs/ai/models/index.md`, `docs/ai/models/mistral/index.md`, `docs/ai/core-concepts/agent/index.md`, `docs/ai/core-concepts/output/index.md`

Facts:
- Mistral provider: model string `mistral:<canonical-name>` (e.g. `mistral:mistral-large-4`), env var **`MISTRAL_API_KEY`**; slim needs extra `pydantic-ai-slim[mistral]`. → `sensing.py` model string + env confirmed.
- `Agent(model, instructions=..., output_type=..., retries=...)`; `run_sync()`; output validated against `output_type` (Pydantic), retries on invalid *shape* only — induction side, never the verdict path. `output_type=str` = plain text. → `sensing.py` matches.
- Requires Python 3.11+ → cleanroom's >=3.14 is fine.
- Live-verified 2026-10-29: the Mistral provider needs the optional package — install
  `pydantic-ai[mistral]` (provides `mistralai`); plain `pydantic-ai` raises ImportError at
  `infer_model("mistral:...")`. Model string `mistral:mistral-large-4` + env `MISTRAL_API_KEY` works.

## Mistral Vibe CLI — `mistralai/mistral-vibe` (installed via `uv tool install mistral-vibe`)

Docs read (2026-10-29):
- `https://docs.mistral.ai/vibe/code/overview` + the in-CLI `vibe:vibe` skill (authoritative internals: CLI params, agents, config)

Facts:
- Headless one-shot: `vibe -p TEXT --agent NAME --max-turns 1 --output text|json|streaming --trust`; programmatic mode never prompts; `VIBE_ACTIVE_MODEL` env overrides the model; project-local `.vibe/config.toml` + `.vibe/agents/*.toml` load when cwd is trusted (`--trust`).
- `active_model` is an **alias**; `[[models]]` maps alias → canonical name (`mistral-large-4`) + provider + thinking. → `.vibe/config.toml` confirmed (keyed on the canonical id `mistral-large-4-0` directly, no custom alias).
- MCP servers via `vibe mcp add NAME --transport stdio --command ...` (for the pack-author agent's TerminusDB access); connectors auto-discovered on the mistral provider.
- Human-facing surface only; machine-driven LLM calls go through pydantic-ai (see docs/IMPLEMENTATION.md).

## Typer — `fastapi/typer` 0.27.3 (CLI framework; PO directive 2026-10-31: use the standard uv-ecosystem CLI framework)

Docs read (2026-10-31): https://typer.tiangolo.com/ , /tutorial/ , /tutorial/first-steps/ ,
/tutorial/commands/ , /tutorial/subcommands/ , /tutorial/options/ , /tutorial/arguments/ ,
/tutorial/testing/ , /tutorial/exceptions/ ; API shapes verified against the installed
package source (`typer/main.py::get_command_name`, `Typer.add_typer`, `typer.Exit`, `typer.testing.CliRunner`).

Facts:
- Install is literally `uv add typer` (the docs' own instruction); pulls click + rich + shellingham.
- `app = typer.Typer(no_args_is_help=True)`; `@app.command()`; command name = function name with `_`→`-` (verified: `init_db` → `init-db`); groups via `sub = typer.Typer(); app.add_typer(sub)` (no name needed — group name comes from the variable).
- Params from type hints + `Annotated[..., typer.Option("--x")]` / `typer.Argument()`; `Path`, `bool` flags, `Optional[str]` all supported.
- Exit codes: `raise typer.Exit(1)`; rich pretty-exceptions ON by default, and `pretty_exceptions_show_locals` defaults to **False since 0.23** (secrets never shown in errors) — we set it explicitly False; disable rich with `TYPER_USE_RICH=0`.
- Tests: `from typer.testing import CliRunner; CliRunner().invoke(app, [...])` (wraps click's runner).
- Shell completion: `--install-completion` / `--show-completion` built in.
- → `src/facty/cli.py` rewritten on Typer; `[project.scripts] facty = "facty.cli:main"`; all prior commands/flags preserved; smoke tests in tests/test_cli.py.

## TerminusDB v12 — additional live-verified quirks (2026-10-31, M2)

- `DELETE /api/branch/{org}/{db}/local/branch/{name}` works (curl-verified), but a
  request with `Content-Type: application/json` and NO body hangs the server —
  the client now sends `Content-Length: 0` and no Content-Type for bodyless
  DELETE/POST (`client.py::_req`).
- v12 has NO branch-listing endpoint (`GET /api/branch/...` → 405) — cases are
  tracked as `Case` registry docs on `main` instead (`cases.py`).
- `DELETE /api/document/...` requires `author` + `message` query params, and the
  `id` must be the full Hash-keyed `@id` (`Case/<sha256>`), not the logical id.

## Framework choice — pydantic-ai confirmed (2026-11-06, PO question)

Surveyed (web, 2026-11-06: langfuse agent-framework comparison + ecosystem data):
LangGraph/LangChain dominate mindshare but optimize for LLM-as-controller agent
loops — the opposite of our neurosymbolic split. Pydantic AI is the one praised
for "explicit type contracts, tests, quick feedback loops" — exactly our shape
(LLM = typed induction function via output_type, tools=[], engine owns verdict).
Instructor is the closest alternative (same pydantic-output idea); DSPy adds
probabilistic prompt *optimization* (a compile step) — not needed while the
engine is deterministic. Decision: keep pydantic-ai; no change.

## TerminusDB embeddings — v12.1 RC only (live-verified divergence, 2026-11-06)

Read https://terminusdb.com/docs/versioned-search-embeddings/ (full page).
Facts: schema-driven embeddings via `@metadata.embedding` {GraphQL `query` (NO
commas allowed), Handlebars `template`}; gate = `"store_indices"` in
`@context @metadata.terminusdb.options`; default model `multilingual-e5-base`
(Q8 GGUF, `passage:`/`query:` prefixes automatic); versioned per commit
(deterministic replay of history); `VECTORLINK_EMBED_CACHE_SIZE` default 20k;
re-embedding on schema change; search answers "what is this about", not
find-by-ID (use WOQL for that).
DIVERGENCE: the page is marked "Release Candidate — TerminusDB 12.1" and our
pinned server reports version 12.0.9 (api/info) — POSTing a schema with
`store_indices` fails with "Unexpected failure in request handler". So on v12 we
embed on the BYO-key path instead: Mistral embeddings API (`mistral-embed`),
disk-cached per text (.cache/embeddings/), vectors content-addressed in the
object store, `EvidenceChunk` docs in TerminusDB, cosine client-side (case scale
= a drawer). All induction-side; verdict path never reads embeddings. Upgrade
path: TerminusDB >= 12.1 → native versioned embeddings. Implemented in
src/facty/search.py; `facty search`, `facty sense --rag`, ingest auto-embeds.

## TerminusDB 12.1.0-rc2 upgrade (2026-11-06, PO approved RC) — live-verified

- Image `terminusdb/terminusdb-server:v12.1.0-rc2` (2026-11-03, latest non-dev tag
  per Docker Hub); compose.yaml + Dockerfile bumped; container re-created; api/info
  reports 12.1.0-rc2. Selftest PASS x4 + e2e DETERMINISM OK on the new version.
- Native versioned search (VectorLink) findings, docs read in full
  (versioned-search, versioned-search-embeddings, versioned-search-indexing,
  versioned-search-quickstart, versioned-search-api-reference):
  schema `@context` with `"store_indices"` must be POSTed to the ROOT document
  endpoint (`/api/document/{org}/{db}?graph_type=schema&full_replace=true`) —
  branch paths reject contexts ("Inserting contexts is not allowed");
  class `@metadata.embedding` = {GraphQL query (NO commas), Handlebars template};
  search = `GET /api/search/{org}/{db}/{ref}?q=..&snippet=true&type=..`;
  index status = `GET /api/index/...`; vectors via `/api/plugin/search-embeddings`.
  In-process engine: `TERMINUSDB_INDEXER_BACKEND=vectorlink` (without it:
  "vectorlink endpoint is not configured"); with it, indexing runs but
  searchable_documents stays 0 until an embedding provider is attached (quickstart
  uses a separate Ollama `embeddings` service; model GGUF from hf.co).
- DECISION: we keep our BYO-key Mistral-embeddings + content-addressed-vectors +
  client-side cosine (works on any version, disk-cached = deterministic replay,
  no HF egress needed — the VM allow-list excludes huggingface.co). Schema now
  carries store_indices + embedding metadata on Fact/ExtractedText so the native
  index is ready when an embedding provider is configured. ADR-0009.
- 12.1 keeps all v12.0.9 endpoint quirks we logged (Set not Array, PUT/POST upsert,
  Hash-keyed @id for deletes, branch path shapes) — selftest green confirms.

- OPERATIONAL (12.1.0-rc2): setting TERMINUSDB_INDEXER_BACKEND=vectorlink WITHOUT an
  embedding provider wedges the server (post-commit indexer worker hangs; /api/ok
  stops answering). Plain 12.1.0-rc2 with store_indices in the schema but no backend
  is fine — commits succeed, /api/index reports the endpoint as unconfigured.
  compose.yaml therefore keeps the backend OFF (commented) until an embedding
  service is added.

## Embedding model CPU question (2026-11-06)

TerminusDB 12.1 default native model `multilingual-e5-base` (278M) is served as a
first-party Q8_0 GGUF from hf.co/vectorlink — 768-dim vectors, 768 bytes quantized;
the official quickstart runs it CPU-only with no external network after the
one-time model pull. So yes: the default runs on CPU. (Our runtime path uses
Mistral's hosted `mistral-embed` via BYO-key instead; swappable via
FACTY_EMBED_MODEL / the schema embedding metadata.)

## Embedding model choice + portability (2026-11-06, PO: local model OFF by default, dims portable, model at least open-weight)

- mistral-embed (our BYO-key default, FACTY_EMBED_MODEL): API returns fixed
  **1024-dim** vectors; the underlying weights are published open-weight by
  Mistral as `mistralai/Mistral-Embed` on HuggingFace under **Apache-2.0**
  (Mistral's open models are Apache-2.0 per help.mistral.ai). Satisfies
  "at least open weight".
- Local/native default (TerminusDB 12.1 VectorLink): `multilingual-e5-base`,
  278M params, **768-dim**, **MIT** (inherited from intfloat/multilingual-e5-base),
  Q8_0 GGUF runs CPU-only. OFF by default in compose.yaml (needs an embedding
  provider service otherwise it wedges the server — see above).
- PORTABILITY implemented: every stored vector blob records {model, dim}; Fact
  and EvidenceChunk docs carry embeddingModel + embeddingDim; search_case and
  semantic_contradictions only compare vectors of the SAME model and dim
  (mismatched vectors are skipped, never compared cross-dim). Switching
  FACTY_EMBED_MODEL re-embeds new content under the new model and leaves old
  vectors inert. Tested (test_mixed_model_vectors_never_compared).

## TrustGraph — `trustgraph-ai/trustgraph` v2.11 (Apache-2.0) — surveyed 2026-11-17, DEFERRED (ADR-0010 §6)

Docs read: repo README + `docs/tech-specs/*` (sparql-query, ontology*, entity-centric-graph, extraction-flows, audit-events, knowledge-core-completeness, data-ownership-model); docs site via `trustgraph-ai/docs.trustgraph.ai` repo (architecture/*, learn/*, guides/{knowledge-graphs,structured-processing,context-cores,policy-filtering,flows,decision-scoring}, deployment/{compose,choosing-deployment,production-considerations}, reference/{containers,maturity}, benchmarks). Code read via GitHub API: `trustgraph-flow/trustgraph/{query/sparql,storage/triples,policy,cores,librarian,extract,gateway,tables,direct/cassandra_kg.py}`.

Facts that touch our code/decisions:
- **No reasoning engine.** SPARQL service (`query/sparql/service.py` + `algebra.py`) = query-only: parse SPARQL 1.1 → triple-pattern lookups → in-memory joins; handler registry has BGP/Join/LeftJoin/Union/Minus/Filter/Group — no Path/recursion, no rules, no fixpoint. Code search for datalog/prolog/HermiT/Pellet/owlrl: zero hits. README: "not a full OWL reasoner". OWL = rdflib parse + structural validation (no circular subClassOf, domain/range reference existing classes) + per-chunk subset selection (fastembed) to guide LLM extraction + reject violating triples. SHACL-AF only for policy filtering (`policy/policy_filter.py`, `sh:SPARQLTarget`/`sh:SPARQLRule` on user context, tri-state Allowed/Filtered/Violation, `urn:graph:policy`).
- **No time-travel versioning.** Live graph table (`entity_table`: PK `((collection, entity), role, p, otype, s, o, d, dtype, lang)`) has no version column; writes LWW, deletes remove rows; no tombstones/soft-delete. Only timestamped snapshots: `triples` table `(workspace, document_id, id uuid, time, metadata, triples)` = context cores (msgpack/.tgx export/import, 3 states offline/online/loaded). Audit = pub/sub audit-events topic (fire-and-forget, unordered across partitions) + PROV-O lineage in `urn:graph:source` / retrieval traces in `urn:graph:retrieval`. Code search for branch/merge/rebase/squash/commit in storage: empty.
- **Storage**: pluggable graph store — Cassandra (own entity-centric single-table overlay; maturity page: "not a graph store per se"), Neo4j, Memgraph (prod-ready), FalkorDB (limited); vectors Qdrant/Milvus; rows Cassandra; objects S3/Garage via librarian; **Pulsar is the mandatory message backbone**. Compose baseline 12GB+ RAM / 8 CPU. No MCP server found in-repo.
- **Ingestion** (the real strength): docling/unstructured decoders, OCR container, chunking, ontology-guided KG extraction, structured rows, turtle/trig import, library docs; flows/blueprints = configurable pipelines. Benchmarks: ingest is LLM-throughput-bound.
- **IAM/workspaces**: JWT (Ed25519) + API keys, reader/writer/admin roles, workspace-scoped queues + storage partitioning + gateway enforcement; SHACL-AF query policies. Mature — the reason to revisit at served multi-tenant scale.
- Decision: defer (ADR-0010 §6). TrustGraph is an ingestion/RAG/governance platform, not a verdict store; TerminusDB keeps reasoning + git-for-data. Its deciders (Laya ONNX ~35ms, cloze DistilBERT) overlap our Strom/label tiers.

## Dagster — `dagster` + `dagster-mcp` (Apache-2.0) — surveyed 2026-11-17 (ADR-0010 §1)

Docs read: docs.dagster.io (Dagster Pipes overview, dagster-instance/`dagster.yaml`, deployment guides), PyPI `dagster-mcp`, changelog.

Facts that touch our code:
- Pure Python, pip-installable; runs anywhere Python runs (containers, SmolVM image, bare metal). **Bake into the OCI image at build time** — the VM has no PyPI egress at runtime (allow-list only).
- Instance storage pluggable via `$DAGSTER_HOME/dagster.yaml`: SQLite file (default, zero infra, single-writer — fine per VM) → Postgres/MySQL when shared. First natural "app CRUD" DB if one is ever needed.
- Execution/deployment: local (`dagster dev`/CLI), Docker code locations, Kubernetes (dagster-k8s + official Helm chart, run-per-op pods), gRPC code locations, Dagster Cloud (managed/hybrid). GraphQL API + sensors for triggering from other systems.
- **Dagster Pipes**: external code in any language/on any machine can be invoked from an asset and report materializations back — external code need not know Dagster. Anti-lock-in hatch for embedding in enterprise workflows.
- **`dagster-mcp` (PyPI)**: OSS MCP server wrapping a local instance — tools for listing assets/jobs, launching runs, reading logs. Run as stdio in the VM (`vibe mcp add`-style). Officially-supported MCP is the Dagster+ hosted one (`mcp.agent.dagster.cloud/mcp`) — unreachable from the VM (egress allow-list), so OSS stdio is the path.
- Portability rule adopted (ADR-0010): asset *logic* = plain framework-agnostic functions over the TerminusDB client; Dagster is a thin shell; pipeline code in git, per-case config as signed TDB docs; headless runner can execute the same docs without Dagster. TDB commits = authoritative lineage; Dagster run history = telemetry only. Verdict path never runs inside Dagster.

## TerminusDB MCP — built into the v12 server (`terminusdb/terminusdb` `builtin_plugins/mcp.pl`) — verified 2026-11-17

Docs read: `docs/MCP_UAT_PLAN.md`, `builtin_plugins/mcp.pl`, `src/cli/main.pl` in `terminusdb/terminusdb`; terminusdb.com `ai-agent-setup`, `llms.txt`.

Facts that touch our code:
- MCP is a **built-in plugin of the server binary**: transport-neutral JSON-RPC 2.0 core (`initialize`, `ping`, `tools/list`, `tools/call`) with two adapters — **stdio** (`run_stdio`) and **HTTP `POST /api/mcp`**.
- Tools wrap the full API surface: db create/list/delete, schema, document CRUD/patch, **WOQL query**, versioned search, branch create/delete, rebase, squash, log, reset, export/import. Their UAT runbook has an agent run the whole lifecycle over MCP alone.
- Consequence: in the SmolVM image, run `terminusdb` MCP over **stdio** and attach with `vibe mcp add <name> --transport stdio --command …` (already the plan in ADR-0005/deps-log for the pack-author agent). No extra package, no extra egress.
- No `terminusdb-mcp` package on PyPI under that name — the server itself is the MCP server.

## TerminusDB v12 WOQL comparisons (Less/Greater/Gte/Lte) — read + live-verified 2026-11-17

Context: Slice 1 demo pack (`bundles/small-business-contract-claim`) needs a numeric
comparison in a rule (`invoice.amount < jurisdiction.smallClaimsLimit`); the rule DSL
previously had equality/`var` only.

Read: `terminusdb/terminusdb` tag v12.1.0-rc2, `src/core/query/json_woql.pl`
(`json_type_to_woql_ast('Less'|'Greater'|'Gte'|'Lte', …)` — operands under `left`/`right`,
compiled to Prolog `'<'/'>'/'>='/=<`); arithmetic siblings Plus/Minus/Times/Divide/Div.
Note: the old `terminusdb-client` 10.2.6 PyPI sdist has NO comparison builders (legacy
WOQL only) — do not use it as a reference for v12 JSON-LD shapes. GitHub release tags
carry no binary assets; the server runs from the Docker image
(`terminusdb/terminusdb-server:v12.1.0-rc2`, via `compose.yaml`).

Live-verified against terminusdb-server v12.1.0-rc2 (docker, :6363): with
`{"@type":"Less","left":{"@type":"Value","variable":"V"},"right":{"@type":"Value","data":{"@type":"xsd:decimal","@value":20000}}}`
inside an `And` next to the valueNum triple, a fact with valueNum 18500 matches `Less`
and `Lte`, not `Greater`. Shapes `{"@type":"LessThan","less_than":[…]}`, `Lt/lt`,
`LessThanOrEqual/…` are REJECTED (HTTP 400 `vio:WOQLSyntaxError`) — v12 renamed them.

Implemented: `woql.compare(op, left, right)` + `woql.fact_value_pattern(...)`;
`rules._condition_parts` handles `{"cmp": "lt|le|gt|ge", …}` with either a literal
(`valueNum`/`valueString`/`valueBool` on the condition) or a fact-to-fact comparison
(`compareToSubject`/`compareToPredicate`, `valueField` default `valueNum`), in
`compile_when` / `compile_constraint_when` / `compile_claim`. All five paths
(literal-cmp rule, fact-to-fact rule, negative case, claim-cmp, constraint-cmp)
verified live on a probe db. Schema: `Condition` gained optional `cmp`,
`compareToSubject`, `compareToPredicate`, `valueField`.

## Web UI stack survey (ADR-0011) — npm metadata + official docs, 2026-11-17

Constraint recap: SmolVM runtime egress = allow-list only (api.mistral.ai,
registry.npmjs.org, api.uprelic.com) → no CDN at runtime; all JS must be baked
into the image at BUILD time (build-time egress is the host's — Dockerfile).
Base image is Debian 12 bookworm with NO node installed → UI build needs a
multi-stage Dockerfile: node 22 in a builder stage, only `web/dist` copied to
the runtime image.

Docs read: svelte.dev/docs/svelte/overview ("a compiler turns declarative
components … into lean, tightly optimized JavaScript" — Svelte 5 is compile-time,
no runtime framework; SvelteKit exists but is not needed since `facty serve` is
the backend); vite.dev/guide/build.html (`vite build` → static bundle servable by
any static host; `base: "./"` for relative asset paths); htmx.org docs + SSE
extension page (htmx 2.x moved SSE to the `hx-ext="sse"` / `sse-connect` extension;
htmx ~14KB min.gz, dependency-free). All read 2026-11-17.

npm registry metadata (latest, registry.npmjs.org, 2026-11-17):

| package | version | license | unpacked | engines | note |
|---|---|---|---|---|---|
| svelte | 5.57.3 | MIT | 2.9MB (dev-only) | node >=18 | compiler; runes $state/$derived/$effect |
| vite | 8.3.8 | MIT | 2.3MB (dev-only) | node ^20.19 \|\| >=22.12 | rolldown-based; static build |
| react / react-dom | 19.3.1 | MIT | 174KB / 7.9MB | | viable but heavier |
| htmx.org | 2.0.11 | 0BSD | ~900KB (~14KB min.gz) | none | SSE via extension |
| lit | 3.3.3 | BSD-3 | 104KB | | web components |
| d3-force | 3.0.1 | ISC | 53KB | none | chosen for the hypothesis graph |
| cytoscape | 3.35.0 | MIT | 5.7MB | | rejected: size |
| elkjs | 0.12.1 | EPL-2.0 OR GPL-3.0 | 8.0MB | | rejected: license + size |
| marked | 18.2.1 | MIT | 592KB | none | packet preview rendering |

Decision (ADR-0011, proposed): Svelte 5 + Vite 8 static build in a Docker builder
stage, served by `facty serve` from `web/dist/`; d3-force + SVG for the graph;
marked for the packet preview; browser print for PDF. No runtime JS deps, no
node in the runtime image.

## Web UI component layer / app shell survey (ADR-0011 addendum) — 2026-11-17

Method: GitHub search sorted by stars + `api.github.com/repos/...` for
license/pushed_at + `registry.npmjs.org` for versions/peers, cross-checked with
2026 "best Svelte UI libraries" lists (dev.to, cssauthor, sveltestarters,
svgrid). All 2026-11-17.

Facts that touch our code:
- **shadcn-svelte** (huntabyte/shadcn-svelte): 9,266★, MIT, pushed 2026-11-16.
  npm `shadcn-svelte` v1.8.1 = the CLI (`npx shadcn-svelte add <comp>` copies
  SOURCE into the project — no registry dependency at runtime). Built on
  **bits-ui** v2.21.0 (3,666★, MIT, peers `svelte` — runes/Svelte 5 native) +
  Tailwind v4. Has a Vite (non-SvelteKit) install guide — matches our plain-Vite
  setup. Component list includes Sidebar, Command, Data Table, Field, Forms,
  **Questionnaire**, **Trace**, and AI Elements (Chat, etc.) — maps 1:1 onto
  our panels. Blocks library ships sidebar app-shell / dashboard blocks.
- **Skeleton v4** (skeletonlabs/skeleton): 6,092★, MIT, pushed 2026-11-17 —
  Tailwind-native design system (tokens, dark mode, theme generator). Docs:
  complements headless libs (bits-ui) but does NOT integrate with Flowbite
  Svelte / daisyUI (class overlap) → pick one styling approach; we pick
  Tailwind v4 + shadcn-svelte, Skeleton optional for theming later.
- Rejected: flowbite-svelte (2,793★ but pushed 2026-06-27 — stale),
  svelteui/sveltestrap (legacy Svelte ≤4 era), attractions (deprecated),
  Svelvet node-graph lib (2,779★ but pushed 2025-02-13 — stale; keep our
  d3-force SVG graph), CMSaasStarter shell (2,377★, active but Supabase/Stripe
  coupled), flowbite-svelte-admin-dashboard (512★, stale 2025-11),
  notus-svelte (868★, stale 2024), salvia-kit (477★, stale 2023). No
  maintained Svelte-native admin shell exists → shell pattern comes from
  shadcn-svelte sidebar blocks.
- Tailwind v4 for plain Vite: `@tailwindcss/vite` 4.3.5, MIT, peers
  `vite ^5.2 || ^6 || ^7 || ^8` (works with our vite 8.3.8). Plus
  `tw-animate-css` 1.4.0 (45KB), `clsx` 2.1.1, `tailwind-merge` 3.7.0 — all MIT.
- Cross-framework pattern references only (not imported): AdminLTE 45.7k★,
  ngx-admin 25.7k★, next-shadcn-dashboard-starter 7.3k★ (all pushed 2026-11).

## Skeleton v4 themes in concert with bits-ui/shadcn-svelte (ADR-0011 theming) — 2026-11-17

Read: skeleton.dev/docs/svelte/design/themes + themes.skeleton.dev + repo tree
`packages/skeleton/src/themes/*.css` (main branch) + shadcn-svelte.com/docs/theming.

Facts that touch our code:
- **24 preset themes ship as plain CSS files**: catppuccin, cerberus, concord,
  crimson, dracula, fennec, hamlindigo, legacy, mint, modern, mona, nosh, nouveau,
  pine, reign, rocket, rose, rosepine, sahara, seafoam, terminus, vintage, vox,
  wintry. Import per theme: `@import "@skeletonlabs/skeleton/themes/{name}";`
  in the global stylesheet; activate with `<html data-theme="{name}">` — a theme
  switcher is just flipping that attribute. Each theme defines light AND dark
  variants in one file (dark mode included, no extra work).
- Themes are pure CSS custom properties under `[data-theme=...]` overriding
  **Tailwind v4's `--color-*` scale** (`--color-primary-500`, `--color-surface-*`,
  plus `--spacing`, `--radius-*`, `--typo-*` tokens). Skeleton's core import sets
  the defaults for the Tailwind `@theme` directive, themes override them → any
  Tailwind-v4-classed component (bits-ui primitives, shadcn-svelte components)
  is themed automatically where it uses the standard scale.
- shadcn-svelte uses its own var convention (`--background`/`--foreground`/
  `--primary`, `background`/`foreground` naming) — to let a Skeleton theme drive
  shadcn-svelte components, map a few lines in our global CSS, e.g.
  `--primary: var(--color-primary-500); --background: var(--color-surface-50);`
  (per theme, inside the same `[data-theme]` scope). tweakcn.com (9.8k★) is the
  shadcn-native visual theme editor exporting Tailwind v4 CSS — drops straight
  into shadcn-svelte; 16+ presets. Both systems are plain CSS, MIT.
- **Theme generator**: themes.skeleton.dev (create + copy CSS into project);
  themes.skeleton.dev also indexes community themes for import.
- Cost note from docs: each registered theme adds CSS bundle size — import only
  the themes actually shipped (we'd register 1–2 + a custom Facty brand theme).
- Fonts via Fontsource (Skeleton's recommendation) — npm, baked at build.
- Candidate presets for a forensic/legal tool: `terminus` (Avenir/Montserrat,
  technical), `sahara` (warm paper — legal-document feel), `cerberus` (neutral
  default); dark variants included in each.

## Mistral Vibe CLI — `mistral-vibe` 3.1.2 (uv tool; harness pkg `mistralai_vibe_local_harness`)

Sources read (2026-11-17):
- `vibe:vibe` skill bundled in the install (`…/site-packages/vibe/plugins/builtins/vibe/skills/vibe/SKILL.md`) — authoritative config/behavior reference; points to github.com/mistralai/mistral-vibe README and docs.mistral.ai/vibe/code/overview
- Installed source: `…/site-packages/vibe/core/config/` (orchestrator.py, layers/, _model_aliases.py) and `…/site-packages/mistralai_vibe_local_harness/vibe/completion_profile/` (compile.py, bounds.py, known_models.py)
- `vibe config schema` (JSON schema of every setting, incl. `$defs/ModelConfig`)
- Live API with MISTRAL_API_KEY: `GET /v1/models`, `GET /v1/model-catalog?surface=vibe-code`
- Verification pattern that costs no LLM call: `vibe -p "ping" --max-turns 0 --trust --output-dir DIR` → `export.json` contains the effective config (models, agents, warnings on stderr)

Facts that touch our code/config:
- **Project config is shared by design**: `.vibe/config.toml` loads only when the folder is trusted; `-p` never prompts, so the sensing fallback runs `vibe -p --agent sensing --trust` with cwd=repo root (`src/facty/sensing.py`) and reads the same file as interactive sessions. Keep it runtime-safe: models/providers/agents only, secrets in `~/.vibe/.env` (host-side). `VIBE_STRICT_CONFIG=1` refuses unknown keys — usable in CI to validate our project config.
- **Layer precedence**: builtin defaults < model-catalog / GrowthBook (session-resolved, read-only) < user `~/.vibe/config.toml` < project `.vibe/config.toml`. `[[models]]` entries merge by `name` (the model key); `alias` is what `/model` and `--model` pick. An alias that is itself a model key, or claimed by two models, resolves to nothing (`_model_aliases.py`).
- **`[[models]]` keys** (ModelConfig schema): `max_context_length`, `auto_compact_threshold`, `max_output_tokens`, `thinking`, `thinking_levels`, `supports_images`, prices, `temperature`, `top_p`.
- **Context window resolution** (harness `compile.py`): explicit `max_context_length` > catalogue entry > known-model table. For `mistral-large-4` all three now agree at **1,048,576** (known table in 3.1.2 + live `/v1/models`, verified 2026-11-17).
- **The status-bar "ctx limit" is the compaction threshold**, not the window: the catalogue/GrowthBook entry `mistral-large-4-0` (aliases `mistral-large-4-0-3`, `mistral-large-4`) ships `auto_compact_threshold=400000` — that was the "400k" we saw. Override the same model key in project config to change it.
- **Threshold bounds** (`bounds.py`): headroom = min(24_000, ceil(window/4)); threshold must be < window − headroom or it is auto-fitted with a warning. Default = min(256_000, window − 60_000). A user-level top-level `auto_compact_threshold` (ours: 200000 in `~/.vibe/config.toml`) applies to every model without its own — set it per-model to override.
- **Thinking levels for mistral-large-4-0 are `low/medium/high` only** (live model-catalog). `"max"` loads with a config warning and the Mistral SDK drops it — highest valid = `"high"`.
- **Agent profiles** live in `.vibe/agents/<name>.toml` (`description`, `active_model`, `thinking`, `enabled_tools`, `instructions`); select with `--agent` / `-p --agent`. NOTE (3.1.3): `safety` is NOT a valid profile key anymore — "sets 'safety', which an agent may not set; it is ignored" — approval behavior belongs to the top-level approval policy (`default_approval_policy` / the built-in ask/accept-edits/smart-approve/auto-approve modes), so our profiles carry no `safety`. Our split: the `mistral-large-4-0` model entry `thinking="high"` (dev + pack authoring), `sensing.toml` pins `thinking="low"` (machine loop stays cheap).
- **Our repo settings** (`.vibe/config.toml`): TWO `[[models]]` rows, NO custom aliases, keys = canonical catalogue ids. (1) `name = "deepseek-v4-1-flash-1017"` — DeepSeek V4.1 Flash, open-weight and **Mistral-hosted** ("Mistral Hosted" in the live catalogue; a valid API id), `thinking = "max"` (the highest it lists: none/low/high/max), `max_context_length = 1048576`, `auto_compact_threshold = 880000`; it is the project `active_model` (PO switched 2026-11-17, open-weights-first per AGENTS.md rule 10). (2) `name = "mistral-large-4-0"` — kept because the `sensing` / `pack-author` profiles pin it and the `vibe -p` fallback sets `VIBE_ACTIVE_MODEL` to it; same 1M/880k/high. Both rows carry identical window/threshold so `/model` switches never change the compaction headroom. Verified via the export pattern under `VIBE_STRICT_CONFIG=1`: `active_model: deepseek-v4-1-flash-1017` and both rows resolve to `1048576 / 880000`, no warnings.
- **Session resume pins the model ABOVE all config** (3.1.2, found 2026-11-17 when a resumed session showed 400k again): each session snapshots `active_model`+`model_name` into its metadata (`core/types.py` `SessionMetadata.config`) at creation; on resume `_apply_restored_pin(SessionPin.ACTIVE_MODEL, …)` (`app_server/_unified_harness_backend_adapter.py`) writes it into the in-memory **OverridesLayer** (`app_server/_session_model.py`), and layer order is defaults < catalog < GrowthBook < user TOML < project TOML < `VIBE_*` env < **overrides** < agent profile < admin (`core/config/default_orchestrator.py`). So a session created while the user-layer default (`mistral-large-4-0-3`, catalogue threshold 400k) was active resumes pinned to that row, and NO config-file or env change fixes it. Fixes: run `/model mistral-large-4-0` in the resumed session (re-pins), or start a fresh session; defensively, `.vibe/config.toml` also overrides the CANONICAL row `mistral-large-4-0` (`max_context_length=1048576`, `auto_compact_threshold=880000`, `thinking=high`); the routed alias `mistral-large-4-0-3` is a catalogue alias of that row (`catalog_model_aliases`), so old resumed sessions resolve to the real limits AND keep the valid API id — verified by resuming an old pinned session headlessly: `active_model` resolves to `mistral-large-4-0` @ `1048576 / 880000 / high`, API call succeeds. NOTE: do not add a `[[models]]` row with `name = "mistral-large-4-0-3"` — an alias that is itself a model key resolves to nothing (`_model_aliases.py`) and the literal routed name is rejected by the API ("Invalid model", code 1500).
- **Machine loops don't read vibe config at all**: pydantic-ai takes the model from code (`mistral:` + `FACTY_MODEL`, default `mistral-large-4`) and per-request settings from `model_settings` — `MistralModelSettings` (pydantic-ai 2.63.0) supports `thinking: bool | 'minimal'|'low'|'medium'|'high'|'xhigh'|'max'`; `src/facty/sensing.py` pins `FACTY_THINKING` (default `"low"`). Only the `vibe -p` fallback backend (`FACTY_SENSE_BACKEND=vibe`) uses the project config, via the `sensing` agent profile (`thinking = "low"` pinned there).
- Env overrides: any setting via `VIBE_` prefix (e.g. `VIBE_ACTIVE_MODEL=mistral-large-4-0` — used by the sensing fallback in `src/facty/sensing.py`; note it does NOT beat a resumed session's model pin, per above).

## MCP (Model Context Protocol) — spec 2025-06-18, implemented by hand in stdlib

Sources read (2026-11-17, via firecrawl scrape of modelcontextprotocol.io):
- `/specification/2025-06-18/basic/transports` — **stdio transport**: client spawns
  the server as a subprocess; JSON-RPC 2.0 messages on stdin/stdout, **delimited by
  newlines, MUST NOT contain embedded newlines**.
- `/specification/2025-06-18/basic/lifecycle` — `initialize` request → response
  `{protocolVersion, capabilities, serverInfo}` (server answers with a version it
  supports if the requested one is unknown); `notifications/initialized` gets **no
  response**; `ping` → `{}`.
- `/specification/2025-06-18/server/tools` — `tools/list` →
  `{tools: [{name, description, inputSchema (JSON Schema, required)}]}`;
  `tools/call {name, arguments}` → result `{content: [{type:"text", text}],
  structuredContent?, isError?}` — **tool execution errors are results with
  `isError: true`, not protocol errors**; unknown method → JSON-RPC `-32601`.

Facts that touch our code (`src/facty/mcp_server.py`, stdlib-only so it runs in
the SmolVM image with no PyPI at runtime; spawned via `facty mcp`):
- One newline-delimited JSON-RPC loop on stdin/stdout; non-JSON lines ignored;
  notifications (no `id`) never answered.
- `initialize` echoes the client's `protocolVersion` if in
  `["2024-11-05","2025-03-26","2025-06-18","2025-11-25"]`, else answers `2025-06-18`.
- `tools/call` wraps `call_tool()`; exceptions → `isError: true` result.
- Parity registry: `TOOLS[*].serve` maps every MCP tool onto its `facty serve`
  path; `tests/test_mcp.py` asserts the serve op registry (`serve.POST_OPS` /
  `GET_OPS`, minus SSE `watch` and meta `ops`) is exactly covered by MCP tools.

## SWI-Prolog inside the TerminusDB image — live-verified 2026-11-17 (ADR-0012)

- `docker exec <terminusdb-container> swipl --version` → **SWI-Prolog 10.0.2
  (aarch64-linux)** at `/usr/bin/swipl`. The terminusdb-server is itself a
  SWI-Prolog saved state, so the image ships the exact runtime the server uses.
- Consequence: a Prolog-dialect translator can run in-image via
  `swipl -l <module>.pl` with **zero new dependencies** — "the same thing
  Terminus itself uses" is literally available as a binary.
- Caveat (already logged in the v12 entry): the server exposes no Prolog-source
  query endpoint — WOQL enters as JSON AST (or GraphQL); Prolog unification
  appears only in variable binding. So a Prolog dialect must be *compiled* to
  WOQL JSON, never executed directly by the server. Design recorded in
  ADR-0012.

## pydantic-graph (bundled with pydantic-ai 2.63.0) — evaluated 2026-11-17, NOT adopted now

Sources read: https://ai.pydantic.dev/graph/ (live-scraped) + installed package
`.venv/.../pydantic_graph/` (ships inside pydantic-ai 2.63.0 — zero install
cost if adopted later).

Facts that touch our decision:
- API in this version: `Graph`, `GraphBuilder`, `StartNode`/`StepNode`/
  `Decision`/`Fork`/`Join`/`End`, `GraphRun`, `GraphRunContext`, `StepContext`,
  reducers, and Mermaid rendering (`mermaid_code`). It is a **typed workflow /
  agent state-machine** library — the docs' own example is an LLM
  write→review→rewrite loop with feedback nodes.
- **No persistence module in this version** (no `pydantic_graph.persistence`;
  durable execution is the separate `pydantic_ai.durable_exec`/Temporal path).
  Checkpoint/replay is in-process run history only.
- Evaluation vs our stack: redundant for the verdict path and the turn
  dispatcher — TerminusDB commits are already the checkpoint store and give
  branch/replay/audit (ADR-0010: TDB is authoritative; a second checkpoint
  system is a cost), and the turn plan is already declarative signed
  Pipeline/Step/Turn docs. Verdict path stays LLM-free regardless (ADR-0003).
- **Concrete advantage when a flow outgrows declarative docs:** the
  pack-factory interview FSM (intent → gap questions → ranked confirmations,
  chat/wizard switching) and codemode retry loops — typed in-process state
  machines with Mermaid diagrams. Adoption rule if used then: pydantic-graph
  is the in-process executor only; every step still commits its Turn doc to the
  case branch (TDB remains the system of record; no second persistence).

- PO rule recorded with the pydantic-graph evaluation (2026-11-17): agentic
  frameworks/libraries are allowed as long as they impose **no ReAct loop and
  no LLM-as-judge** — verdict path: no LLM at all (ADR-0003); other flows: LLM
  only in designated nodes, outputs gated through ops (typed, committed,
  replayable). Recorded in AGENTS.md rule 1 and IMPLEMENTATION.md.

- **Adopted 2026-11-17 for the questionnaire loop** (`src/facty/interview.py`):
  pydantic-graph executes the interview FSM (RunPhase → GapAnalysis →
  AskQuestion → CommitAnswer → … → Assemble). API facts verified live against
  the bundled version: `GraphBuilder(state_type=…, deps_type=…, output_type=…)`
  + `b.add(b.node(Cls), b.edge_from(b.start_node).to(Cls))`; nodes are
  `@dataclass` `BaseNode` subclasses whose `run(ctx)` return hint drives edges;
  `graph.run_sync(state=…, deps=…, inputs=StartNode())` returns the End output;
  Mermaid via `Graph.render()` (no `mermaid_code` in this version). Rule kept:
  in-process executor only — every node commits its Turn doc via
  `turn.execute_one_turn`, TDB stays the system of record.

## pydantic-ai `durable_exec` — explored 2026-11-26 (PO question), NOT adopted now

Live-verified against the installed pin (**pydantic-ai 2.63.0** slim + mistral
extra, Python 3.14 — read from `.venv`, not docs):

- `pydantic_ai.durable_exec` ships in 2.63.0 with no extra install. The core
  is a **capability attached to an Agent** (`BaseDurabilityCapability` +
  `DurableOperationBackend`, two tiers: `CallableOperationBackend` /
  `RegisteredOperationBackend`). The durable unit is an **agent run**, not a
  graph: journaled operations = model requests, message compaction,
  event-stream handlers, toolset call/get-tools/validate (incl. MCP),
  workspace calls, capability operations. IDENTITY/JSON codecs; persisted op
  names (`JournalOperationNamer`) are compatibility data, never renamed
  casually. **It does NOT make pydantic-graph FSMs durable** — the interview
  FSM's durability stays its per-node Turn commits.
- Engines are lazy subpackages raising instructive ImportError without the
  extra: `temporal` (`temporalio`; sandboxed workflow runner, replay-isolation
  guard), `dbos` (`dbos>=2.10.0`; `DBOSDurability` "routes model requests,
  MCP I/O, and event handlers through DBOS steps" — active only inside our
  own `@DBOS.workflow`; outside a workflow the run is a normal non-durable
  agent run), `prefect` (server-based). Package-internal AGENTS.md names
  Temporal/DBOS/Prefect/Restate as compatibility targets — no Restate engine
  in this version. None of the three SDKs is installed in our venv.
- Harness docs (pydantic.dev durable-execution/workspaces pages — **newer
  than our 2.63.0 pin, treat UX details as version-drifted until pinned**):
  durable runs record the workspace reference and any worker's replay
  reattaches to that environment (`conversation_id_from_run_id` ties message
  history across workflows); DBOS workspace runs execute tool calls
  sequentially — recovery replays each recorded result; Temporal replay
  re-runs approval listeners, so external effects must be idempotent (same
  discipline as our ops gate). The supported-workspaces table includes
  **"Smol Sandbox — a smolvm microVM on your machine"** (Apple-silicon Mac or
  Linux+KVM) as a first-class harness workspace — upstream has absorbed our
  isolation substrate into the harness line. Relevant only if/when we adopt
  `pydantic-ai-harness`, not in the 2.63.0 slim pin.
- DBOS external facts (dbos.dev): checkpoints completed steps in **Postgres**
  ("workflows, background jobs, queues, scheduling directly inside your
  application, using your existing Postgres database"); suspends long-waiting
  workflows to the database and resumes after crash/restart. **dbos package
  not installed here — license + Postgres schema need a live check before any
  adoption commit.**
- Evaluation vs our stack (matched against `turn.py`/`interview.py` as read):
  the dialogic journey's *epistemic* state stays on the case branch (Turn
  docs; frames derivable; replay = branch + `FACTY_SENSE=cache` — unchanged).
  `durable_exec` would own only the *mechanical* loop: sensing/tool-call
  retries without duplicate spend, multi-day slot waits (workflow suspension
  instead of the current client-held `awaiting` handshake — `execute_step`
  returns options and commits nothing, the UI re-invokes with
  `--choice/--value`), crash-resume of exploratory agent runs (ADR-0013
  `exploratory` profile) and codemode retry loops. The interview FSM at
  current scale needs none of it: a crash costs ≤ one turn; `next_step`
  resumes from the branch.
- Adoption rule if/when the exploratory profile is scheduled: the journal
  never holds decision state (extends the pydantic-graph "no second
  persistence" rule) — a frame/topic push happens only after its Turn
  commits; journaled LLM steps must replay identical under `FACTY_SENSE=cache`
  (resume-consistency check in selftest). Engine order: DBOS first (library +
  Postgres, no server; costs one extra system DB in the SmolVM image, baked at
  build time), Temporal only for fleet-scale hosted multi-day runs, Prefect
  last (server overlaps `serve.py`, adds nothing we need).
- What `durable_exec` does NOT solve: the topic-stack/frame artifact itself.
  A Frame/TopicStack doc type on the case branch (frame = deterministic
  function of committed state: forward/backward chaining results, hypothesis
  rankings/priors, constraint solutions) is an artifact-model design task
  that comes first; durability coordinates the journey through frames, TDB
  stores them.
- Decision: keep pydantic-graph for the interview loop; revisit `durable_exec`
  (+DBOS) when ADR-0013 moves the exploratory profile from proposed to
  scheduled. Sources: installed `.venv/.../pydantic_ai/durable_exec/` tree
  (incl. its internal AGENTS.md) + METADATA extras, pydantic.dev harness
  docs (durable-execution, workspaces), dbos.dev.

## TerminusDB JS/TS distribution — surveyed 2026-11-30, adopt the client at the next UI pass

- `@terminusdb/terminusdb-client` **v12.0.0** (npm; repo
  terminusdb/terminusdb-client-js, updated 2026-11; last publish
  2025-12). TypeScript-first: generated declarations in
  `dist/typescript`, "TypeScript works out of the box with `import`"
  (README §TypeScript); WOQL functions accept `"v:name"` strings or
  `Var`/`Vars`; shared result/error shapes importable by name.
  Version-matched to our server (v12). Crucially clean: the viewer
  classes (`View`, `WOQLResult`, `WOQLTable`, `WOQLGraph`) were
  deprecated in 12.0.9 and REMOVED in 12.1.0 — the client is now
  connect+query only, zero UI opinions dragged along.
- Integration rule (ADR-0010 parity): in the browser the package is a
  typed WOQL builder — `import { WOQL }`, build the query, POST the
  JSON to the serve gateway's read-only query surface. The browser
  never holds TerminusDB credentials and never talks to :6363
  directly; `WOQLClient`'s connection class (it targets TerminusDB's
  own API paths) stays server-side if used at all.
- The React SDK family — `@terminusdb/terminusdb-documents-ui` v6.0.10
  (`FrameViewer`, schema-driven document views),
  `terminusdb-react-table`, `terminusdb-react-components` v4.3.1,
  `terminusdb-react-graph` **v0.0.4** (pre-1.0), `terminusdb-console`
  — is React-only; our web UI is Svelte 5 (ADR-0011 survey), so none
  of it is adopted. Two borrowings noted as patterns, not packages:
  schema-driven document views (FrameViewer reads a schema and
  renders per-type forms — facty's artifacts are TerminusDB documents
  with a committed schema, the same trick is doable in Svelte), and
  their console's graph/table surfaces as UI-design references
  (landscape-2026.md).
- The `terminusdb` npm package itself (v12.0.9) is the SERVER
  distributed via npm — not needed; we run the container image.
- Decision: adopt `@terminusdb/terminusdb-client` for the web-UI pass
  (WOQL builder + typed shapes, routed through the gateway); do not
  adopt the React SDK; graph rendering stays `d3-force` (already a
  dependency, mature — versus their react-graph at v0.0.4).
- Sources: npm registry metadata (both searches), the
  terminusdb-client-js README (v12 sections incl. TypeScript and the
  viewer-removal note), the terminusdb-documents-ui README
  (FrameViewer usage).

## GLM 5.4 on Mistral Cloud — zai-glm-5-4, surveyed 2026-12-02, config-ready, scope-gated

- The announcement (mistral.ai/news/glm-5-4, 2026-12-02): Z.ai's
  flagship coding/agentic model, day zero on Mistral Cloud — Loop
  Transformer, image input support, 1M-token context. The model page
  exists in Mistral's docs (docs.mistral.ai, GLM-5.4).
- Live catalogue (GET /v1/models, 2026-12-02): id `zai-glm-5-4`
  ("Z.ai GLM-5.4 OPD FP8"), max_context_length 1,048,576, type base.
  The `-latest` aliases (`zai-glm-latest`, `glm-5-latest`, …) still
  point at zai-glm-5-3 as of the check — pin the canonical id, as the
  config rows do.
- **The scope gate (live-verified)**: chat/completions on
  zai-glm-5-4 returns HTTP 403 `api_key_scope_not_allowed` (code 1912)
  for the subscription token (scope `APIKeyScope.vibe`): the model is
  in the catalogue but not yet enabled for that key scope. Retried
  after 60s: same. zai-glm-5-3 through the same key: HTTP 200 — the
  pinned default (and everything facty runs: FACTY_MODEL /
  BENCH_MODEL / the sensing fallback) is unaffected. The stale
  pay-per-use keys on file (auth.json `mistral`, ~/.vibe/.env
  MISTRAL_API_KEY) return 401 on direct calls — not usable levers
  until re-minted.
- Config (the deliverable): a `[[models]]` row for `zai-glm-5-4`
  (provider mistral, thinking "max", window 1,048,576,
  auto_compact_threshold 880000 — the established threshold) added to
  BOTH `~/.vibe/config.toml` (host) and the project
  `.vibe/config.toml` (committed, this PR). Selection resolves
  end-to-end (the headless `vibe --model zai-glm-5-4` run reached the
  API and was refused only by the scope gate). When Mistral enables
  the scope for the subscription, `/model` just works.
- Not adopted as any default: active_model stays zai-glm-5-3
  everywhere until the scope lands and a real session on 5.4 has
  proven the thinking ladder ("max" assumed same as 5.3's
  none/low/high/max; untested — the scope gate blocked the live run).

## LadybugDB pg_ladybug (Postgres extension) — read 2026-12-02, hosted-tier candidate, not a substrate change

Read end to end (docs.ladybugdb.com/integrations/postgres). What it
is: a PostgreSQL extension (PG17+) that embeds the Ladybug engine
(liblbug v0.19+ via the C API) inside Postgres. Two modes:

1. **Cypher over registered Postgres tables** (`ladybug.register_node`
   / `register_edge` or node_*/rel_* naming): the Ladybug planner
   detects all tables share the same database and rewrites the whole
   MATCH pattern into a single SQL JOIN, extracted from the EXPLAIN
   plan and run natively via SPI; results stream via SETOF record.
2. **Cypher-only Ladybug tables** living in `$PGDATA/storage.lbdb` —
   the embedded engine with its storage inside Postgres's data
   directory. Mixed mode unsupported in this release.

Also noted: a separate `postgres` EXTENSION — standalone Ladybug
ATTACHing to a Postgres database as a remote source (federation, the
other direction; watch-item for the repo-state layer).

Mapping against ADR-0019/0020, recorded so the decision stays clean:
- Mode 2 = the same architecture (git is the system of record; the
  Ladybug session view stays disposable — only its file location
  moves into $PGDATA). This is the interesting one: the hosted
  superset's per-tenant gateways can run the Ladybug view INSIDE each
  tenant's Postgres — the graph engine rides the most-managed
  substrate there is, at zero architectural change. Named candidate
  for the hosted tier's view deployment.
- Mode 1 (Postgres tables AS the graph store) contradicts ADR-0019
  (Postgres as system of record) — rejected for the artifact layer.
- Local/dev shape unchanged: embedded file per case stays the
  simplest; pg_ladybug is an ops-tier option, not a default.

## Rust cleanroom (slice 1) — crates, versions, verification (2026-12-09)

Scope: the first vertical slice of the Rust port — the Rust workspace with
`facty-model` (typed artifact model + schemars), `facty-engine` (chain →
prune → rank → verdict), `facty-bundle` (manifest + content hashes + Ed25519
verification), `facty-cli` (`facty-rs verify|run|selftest`). Rule-8 status:
versions and the API facts the slice relies on are logged here; the full docs
read for each crate is owed before the port grows (debt noted below).

Versions resolved (Cargo.lock, 2026-12-09): serde 1, serde_json 1, schemars
1.2.3, sha1 0.10.7, sha2 0.10.9, base64 0.22, ed25519-dalek 3.0.0, clap
4.6.10, anyhow 1, thiserror 2.

Facts that touch the code (verified live, not from snippets):

- **Canonical manifest bytes.** Python signs `json.dumps(manifest,
  sort_keys=True, separators=(",", ":"))`; serde_json's default map is a
  BTreeMap and `to_vec` is compact, so the bytes match for the ASCII-only
  manifests we ship. Verified by verifying all seven signed bundles
  (fingerprint + content hashes + Ed25519) — `facty-rs selftest`.
- **ed25519-dalek 3.0.0:** `VerifyingKey::from_bytes(&[u8; 32])` +
  `verify_strict(message, &Signature)`; `Signature::from_bytes(&[u8; 64])`.
- **serde behaviour used:** missing required fields are errors (asserted in
  `facty-model` tests); unknown fields are ignored; `#[serde(flatten)]` keeps
  the JSON-LD value trio flat (`valueString`/`valueBool`/`valueNum`).
- **The `@type` discriminator** is not carried in the typed structs; it is
  re-attached at the artifact boundary (`Verdict::to_doc`), matching
  `schema.py`'s Verdict/Ranking classes.

Verified 2026-12-09: `cargo test` (10 tests incl. the 7-bundle acceptance
test), `facty-rs selftest` → 7/7 PASS, release binary 1.6 MB, the
seven-bundle selftest under the 10 ms resolution of `/usr/bin/time`.

Owed before the port grows: read the official docs for serde, ed25519-dalek,
clap, sha2 and base64 end to end (the API shapes above came from compiling
plus the acceptance test, not full docs reading); add rustfmt/clippy to CI
(both now installed locally and clean); re-verify the canonical-JSON
equivalence if any manifest field ever becomes non-ASCII.

## regex — `regex` 1.x (facty-gate, mechanical gate port) — 2026-12-09

Docs read: docs.rs API surface actually used (`Regex::new`, `find`,
`find_iter`, `captures`, `is_match`, `(?m)` mode). Facts that touch the code:
the engine is linear-time and does not support lookaround, so the gate's
`_DATA` pattern (`(?!function\b)`, a negative lookahead in Python) was
rewritten as a prefix match plus a suffix check. Ported shapes: the R1
scaffold / comment / function / data regexes from `_hollow_test`. Verified by
the parity run (express 30/30, local gate corpus 6/6, same verdict, reasons
and summary).

## Model switch — `deepseek-v4-1-flash-1017` on max thinking, every surface (2026-12-09)

PO directive. Applied to: `.vibe/config.toml` (`active_model`, thinking max),
`.vibe/agents/sensing.toml` (max, replacing mistral-large-4-0/low),
`src/facty/sensing.py` (`FACTY_MODEL`/`FACTY_THINKING`/`VIBE_ACTIVE_MODEL`),
and `facty-bench/bench/llm.py` (both model defaults). Live-verified with the
subscription token:

- pydantic-ai `mistral:deepseek-v4-1-flash-1017` + `model_settings={"thinking": "max"}`
  → HTTP 200, usage reported.
- Raw chat completions: `"thinking": "max"` → **422 extra_forbidden**;
  `"reasoning_effort": "max"` → 200. The bench's stdlib client sends
  `reasoning_effort`; pydantic-ai maps `thinking` itself.

## Sensing cache is model-agnostic — bust it on a model switch (2026-12-09)

`sensing.py` hashes the cache key as `<backend>|text|<prompt>` — the model id
is not in the key. The 2026-12-09 switch to `deepseek-v4-1-flash-1017`
therefore reuses claims produced by `zai-glm-5-3` unless the cache is
cleared. Rule recorded: after any model change, move `.cache/sensing` aside
before a measured run (the earlier express re-sense did exactly this). A
future fix could add the model id to the key; that invalidates existing
caches, so it is a deliberate migration, not a drive-by change.

## ureq — `ureq` 2.12 (Rust live sensing + the bench model arm) — 2026-12-09

Docs read: docs.rs API surface used (`ureq::post`, `.set`, `.timeout`,
`.send_string`, `Response::into_string`, `ureq::Error::Status`). Facts: ureq
2.x is blocking, pure Rust, rustls by default; the Mistral chat endpoint takes
the auth header as `Authorization: Bearer …`. Live-verified from both crates
(the gate's `--live` sensing and the bench's `one_shot` arm) — requests and
responses succeed against `api.mistral.ai`. The wire field for max thinking is
`reasoning_effort` (not `thinking`, 422) as logged above.

## Rust dependency review — current practice, versions verified on crates.io (2026-12-10)

A pass over every direct dependency, checked against the crate index and the
2026 community guidance (rmcp, axum vs actix, ureq 3, the chrono advisory,
supply-chain tooling). Latest versions read from `cargo search` on
2026-12-10; API facts read from the installed crate source, not blog posts.

| Crate | Was | Now | Why |
|---|---|---|---|
| `ureq` | 2.12 | **3.6** | 3.x is the current line; 2.x is maintenance. API changed: `RequestBuilder::header` (was `.set`), `send_json`, `Response::body_mut().read_to_string()`, and `Error::StatusCode(u16)` carries no body — so the client sets `http_status_as_error(false)` and reads the status itself to keep the API's message in our errors. Live-verified: two cache-miss calls, verdict unchanged. |
| `sha2` | 0.10 | **0.11** | Current RustCrypto release. `Sha256::digest` and the `Digest` trait are unchanged for our calls; bundle fingerprints and signature verification still pass, which is the check that matters (the manifest hash is a wire format). |
| `sha1` | 0.10 | **0.11** | Same family, one call site (derivation ids). |
| `base64` | 0.22 | **0.23** | Current; `STANDARD` engine and the `Engine` trait are stable across it. |
| `clap` | 4 | **4.6** | 4.x is still the current major; no 5.x exists. Pinned to the minor we build against. |
| `serde` / `serde_json` / `schemars` / `anyhow` / `thiserror` | 1 / 1 / 1 / 1 / 2 | 1.0.228 / 1.0.157 / 1.2 / 1.0 / 2.0 | Already current majors; pinned to exact minors for reproducible builds. |
| `ed25519-dalek` | 3 | 3.0 | Current major. Signing landed with `pem` + `pkcs8` features and `getrandom` 0.3 (fill a 32-byte seed; `rand_core` is not needed for that), plus `jiff` for the manifest timestamp. The key file must be PKCS#8 **v1** (48-byte DER): encoding the `SigningKey` directly emits v2 with the public key attached, and Python's `cryptography` rejects it with "extra data". `KeypairBytes { public_key: None }` produces v1; a test pins the byte shape, and both directions were checked live. |
| `regex` | 1 | 1.13 | Current; unchanged. |

Adopted for the slices that need them, not added early (an unused dependency is
noise a reviewer has to check):

- **`jiff` 1.1** for timestamps when `bundle sign` lands. **`chrono` is out**:
  RUSTSEC-2026-0543 (2026-09-14) marks every chrono version unmaintained with
  no patch and recommends jiff or time. Nothing in the workspace uses a date
  crate today; the rule is now written down before the code needs it.
- **`rmcp` 3.13** for `facty mcp`, the official Rust MCP SDK (MCP spec
  2026-07-28, tokio async, `default-features = false` plus the features we use —
  its default `chrono` feature would pull the unmaintained crate in).
- **`axum` 0.8** + tokio for `facty serve`. The 2026 consensus is axum as the
  default and actix-web only where thread-per-core determinism pays for the
  actor model; a JSON gateway with SSE is squarely axum territory.

Adopted now:

- **`insta` 1.49** — the gate's decisions are documents, so they are
  snapshot-tested (`crates/facty-gate/tests/decision_snapshots.rs`). A
  change to a check detail or a trace line is a reviewable diff instead of a
  silent pass because the verdict still matched.
- **`rust-toolchain.toml`** pins 1.100.1 with rustfmt and clippy, so CI compiles
  what a contributor compiles. `Cargo.lock` is committed (binary workspace).

Considered and deliberately not adopted:

- **`cargo-nextest`**: the recommended CI runner, but the suite is 60 tests in
  ~1.4 s warm — nothing to schedule around. Revisit when the suite gets slow.
  (Note for later: 0.9.125–0.9.149 carry GHSA-vc25-qg58-w57c; use ≥ 0.9.150.)
- **`cargo-deny`**: the advisory + licence policy gate is worth having, but the
  simpler `rustsec/audit-check` action covers advisories with no policy file to
  maintain, and that is what CI runs today.

## PMAT — `paiml/paiml-mcp-agent-toolkit` 3.47.1 (spike, 2026-12-11) — not adopted

Status: subprocess adapter landed 2026-12-11. No crate depends on it — `pmat`
is invoked as a binary, so the engine's dependency set is unchanged. The
adapter is `crates/facty-gate/src/pmat.rs` (behind `facty senses` and the
`facty mcp` server) and it was built against the measurements in
[spike-pmat-adapter-2026-12-11.md](spike-pmat-adapter-2026-12-11.md).

Docs read (2026-12-11):
- `README.md` on `master` (surfaces table, MCP quickstarts, the four
  transport gotchas, feature-availability notes)
- `docs/cli-reference.md` (thin: three commands, links to `docs/guides/)
- `cargo`/release metadata: `v3.47.1`, assets for six targets, MIT
- Not read: `docs/SPECIFICATION.md`, `docs/TDG_SPECIFICATION.md`, the ADR
  directory, and the `docs/architecture/` set. Rule 8 is satisfied for a spike,
  not for a dependency.

Facts that touch our code:
- Binary is `pmat`; MIT; `aarch64-apple-darwin` tarball sha256-verified against
  the published `.sha256`. MSRV 1.91, release 3.47.1 published 2026-12-08.
- Three surfaces share one tool registry: CLI, MCP stdio (`pmat --mode mcp`),
  MCP streamable HTTP (`pmat serve --transport http`, mandatory
  `PMAT_MCP_HTTP_TOKEN` of 16+ characters, endpoint is `/` not `/mcp`, and
  clients must send `Accept: application/json, text/event-stream`).
- `analyze complexity --format json` returns per-function violations
  (`{severity, rule, value, threshold, file, line, function}`) plus a summary.
  0.05 s over 54 files. `--files <path>` scopes to one file (the incremental
  path a gate needs).
- `tdg` returns a graded score with a cap rule; `tdg baseline create|compare`
  is the regression mechanism, and it is the only usable form of a complexity
  rule (see spike Findings 2 and 3).
- `analyze satd` and `analyze vacuous-tests` report a census of files they did
  not read. Carry that into any adapter: a skipped file must produce no fact,
  so the rule cannot fire and the verdict stays `unproven`.
- README advertises mutation testing at 85% kill rate; 3.47.1's `--help`
  carries no mutation subcommand. Do not plan around that feature on this
  build.
- `demo`, `org` and `agent` are absent from the default build; feature sets
  differ per build, so pin the version and re-check the command list on
  upgrade.

Considered and deliberately not adopted:
- **Crate dependency**: rejected. `facty-engine` keeps four dependencies, and
  none of this belongs in the verdict path. An adapter would shell out from
  `facty-gate` behind a flag.
- **TDG as a gate input**: rejected for now. A repository-wide grade capped by
  one file answers a different question from "did this diff regress".

## Full-stack Rust web framework survey (ADR-0023) — read 2026-12-11

Docs read (2026-12-11):
- `https://laravel.com/rust` (feature matrix), `https://laravel.com/blog/introducing-laravel-for-rust`
- `https://github.com/laravel/rust-framework` (repo root)
- `https://docs.rs/laravel-rust/latest/laravel/` — crate root: module list, feature list
- `https://docs.rs/laravel-rust/latest/laravel/view/index.html` — the `view` module
- `https://docs.rs/laravel-rust/latest/laravel/workflow/index.html` — the `workflow` module
- `https://crates.io/api/v1/crates/{laravel-rust,topcoat,loco-rs,axum,minijinja,askama,leptos,dioxus}`
- `https://raw.githubusercontent.com/tokio-rs/topcoat/main/README.md` and `.../llms.txt`
- `https://www.infoq.com/news/2026/11/topcoat-rust-framework/`

Versions (crates.io, 2026-12-11):

| crate | max stable | first release | downloads |
|---|---|---|---|
| `laravel-rust` | 0.3.0 | 2026-11-29 | 186,380 |
| `topcoat` | 0.12.1 | 2026-04-17 | 186,109 |
| `loco-rs` | 1.4.0 | 2023-11-23 | 841,672 |
| `cot` | 0.8.0 | 2018-05-28 | 28,073 |
| `leptos` | 0.8.23 (0.9.0-rc2) | 2022-10-07 | 7,039,441 |
| `dioxus` | 0.7.10 (0.8.0-alpha.4) | 2021-01-20 | 4,327,735 |
| `askama` | 0.16.1 | 2017-02-15 | 69,070,724 |
| `minijinja` | 3.1.0 | 2021-09-23 | 53,171,784 |
| `axum` | 0.8.9 | 2021-07-22 | 668,318,761 |

Facts that touch our code:
- `laravel-rust` is MIT, built on **axum + tokio** and re-exports `axum`. Nine
  releases in its first twelve days (0.1.0 → 0.3.0), so minor versions break.
  → pin an exact `0.3.x` in `facty-serve`; never use a caret range across minors.
- Modules available: auth, broadcast, cache, config, console, container, context,
  cookie, crypt, db, embed, errors, event, feature, foundation, hash, head, http,
  inertia, lottery, mail, model, notification, numeric, pagination, prelude,
  process, queue, redis, routing, schedule, search, session, slack, sms, storage,
  str, stream, task, testing, time, url, validation, view, workflow.
  → these replace work ADR-0021 and task 006 planned to hand-roll.
- **`minijinja` and `inertia` are both default features.** `minijinja` renders
  `.html` views in Jinja syntax from `resources/views`, dotted names map to
  directories (`users.index` → `resources/views/users/index.html`), `data!` builds
  the view data, `Engine` adds other template languages, `vite` renders asset tags.
  `inertia` serves React/Vue/Svelte pages with SSR. → templates are the no-JS path;
  Inertia stays an untouched escape hatch.
- `workflow` is durable multi-step execution: `#[workflow]` on a `Queueable`
  struct, `async fn handle(self, run: &Run)`, `run.step("name", fut).await?`,
  `run.sleep(3.days()).await?`. Each step's result is recorded in a store and a
  stopped run resumes from the last recorded step; each advance is a queue job.
  → this is task 006 T1.1's run state machine, already built.
- Migrations target Postgres/MySQL/SQLite behind one schema API; models carry
  compile-time-typed columns. → covers ADR-0021 without a second migration tool.
- `topcoat` (tokio-rs, Carl Lerche) self-describes as "Early-stage and
  experimental. Expect breaking changes." Its repo ships `llms.txt`, `AGENTS.md`
  and `.agents/skills`, and `demos/admin` — the most agent-native of the field and
  the closest to true Rust-in-the-browser views.
  → rejected for now (novel `view!` language plus explicit instability), revisit
  if `laravel-rust` disappoints.
- `loco-rs` is the only 1.x in the field with three years behind it.
  → the fallback if the chosen framework churns unacceptably.

Considered and deliberately not adopted:
- **WASM frontend (Leptos, Dioxus, Topcoat views)** for the dashboard. It is the
  only way to share *compiled* types with the browser, but it adds a WASM
  toolchain to the image and picks the least agent-covered UI surface available,
  on a screen ADR-0020 already calls read-mostly. The drift it would fix is
  covered instead by rendering from `facty-model` structs plus `schemars` schemas.
- **askama** as a second template engine. Its compile-time-checked templates are
  strictly safer than MiniJinja's runtime names, but two engines is one too many.
  → the escalation if template drift survives render tests.

## Laravel Rust official docs — full read (2026-12-11, `laravel-rust` 0.3.0)

Read at the PO's direction, so the application follows stock conventions and a
0.4 bump stays mechanical. The framework keeps its docs as markdown in the repo,
which is where the sections below come from; the published site at
`https://laravel.com/rust/docs` renders the same text but truncates long pages
when fetched.

Docs read (2026-12-11). `docs/` holds 71 files.

Read in full: `structure.md`, `views` (site, 26k, delivered whole),
`workflows.md`, `upgrading.md`.

Read in part, because a page fetch caps at about 32k and the text past the cap
was not retrieved: `installation` (site; toolchain, scaffolding, project naming,
database setup — the production and Cloud sections were not read), `templates`
(site; displaying data, escaping, expression, control structures, layouts —
components, helpers and Vite assets were seen as headings only), `upgrade.md`
(the unreleased section and the database-queue index migration), `routing`,
`models`, `database`, `testing`, `inertia`, `lifecycle`, `console`.

Known by heading only, not read: `migrations`, `validation`, `requests`,
`events`, `mail`, `search`, `deployment`, `development`, `prelude`,
`configuration`, `packages`, `handlers`, `middleware`, `queues`, `cache`,
`scheduling`, `tasks`, `tracing`, `verification`, `feature-flags`, `processes`,
`http-client`, `errors`, `logging`, `session`, `csrf`, `cookies`, `encryption`,
`hashing`, `strings`, `urls`, `time`, `pagination`, `filesystem`, `schema`,
`seeding`, `factories`, `model-relationships`, `authentication`,
`authorization`, `passwords`, `social-login`, `broadcasting`, `websockets`,
`notifications`, `slack`, `sms`, `rate-limiting`, `redis`, `lottery`, `head`,
`documentation`.

The gap to close before `facty-serve` is written: the full `upgrade.md` log and
`migrations` (the ADR-0021 schema needs it) are the two that bite.

Facts that touch our code:
- **Toolchain: Rust 1.99+, Node.js, Git.** The frontend is built by Vite into
  `public/build/`; `package.json` and `vite.config.ts` sit in the root.
  → Node is build-time only. The runtime image still ships no node.
- Rust 1.99 is the framework's floor; the workspace declares no `rust-version`
  today (host is 1.100.1). → declare `rust-version = "1.99"` in `facty-serve`.
- Scaffold default is **Inertia + React + TypeScript + Tailwind + Vite Plus**.
  `laravel new --rust` produces that. The views guide nonetheless names
  server-rendered HTML (and HTMX) as a supported use of views, alongside
  Inertia's root view and HTML emails. → templates are supported, not a fork;
  the scaffold's frontend is stripped in `facty-serve`.
- Root layout: `Cargo.toml`, `build.rs` (rebuilds on new migrations), `.env`,
  `package.json`, `vite.config.ts`, `database/migrations/`, `database/seeders/`,
  `src/`, `resources/`, `public/`, `storage/`, `bootstrap/ssr/`, `tests/`.
- **`[lib]` must stay named `app`** (imports are `use app::models::User`).
  The `[package]` name may change. → keep `app`.
- `src/app.rs` `configure` registers migrations, service providers, the auth
  guard, route files and middleware. `src/main.rs` serves with no arguments and
  runs a console command when given one. `src/testing.rs` reuses `configure`,
  adds `for_testing` (reads `.env.testing`) and `refresh_database`.
- **Attribute-based registration:** commands, schedule, listeners, jobs,
  services, feature flags and config sections are discovered by attribute in any
  declared module; they are *not* listed in `app.rs`.
- **Undeclared modules fail silently:** "Rust compiles only the modules you
  declare. If you forget a `mod` line, Rust skips the file without a warning,
  and nothing in it runs." → the one convention with no compile error; goes in
  review checklists.
- `src/routes/api.rs` routes are **automatically prefixed `/api`** and are
  stateless; `web.rs` carries sessions, encrypted cookies, CSRF and Inertia;
  `channels.rs` authorises broadcast subscriptions. Handlers live in
  `src/http/handlers/` with one module per resource; middleware in
  `src/http/middleware/`. → the ops registry maps onto `api.rs` exactly.
- Views: `.html` in `resources/views`, MiniJinja/Jinja, every `{{ }}` escaped.
  `view("users.index", data! { users, title => "Users" })`; `()` when there is
  no data; `route.view("/about", "about")` for static pages; dot notation maps
  to subdirectories; `laravel::view::exists`; `.render()?` yields `Html`, then
  `.into_string()`. Global data via `views.share(..)` inside `with_views` in
  `src/app.rs`. `app_name` and `app_url` are always available.
- **A missing view, or a template referencing an unpassed variable, returns
  500** — and in debug mode the error page names the template's file and line.
  → a vanished field is loud, not a blank cell.
- **Passing a `#[derive(Serialize)]` struct to a view lets the compiler verify
  that every handler supplies all required fields** (the views guide recommends
  it when several handlers share a view). → this replaces "add askama for
  compile-checked templates"; use a view struct per shared view instead.
- Workflows live in `src/workflows/`. `handle` **replays from the top on every
  advance**: stored step results are replayed, then the next unrecorded step
  runs. Enforced rules: all I/O inside steps (awaiting anything but an operation
  on `&Run` fails the run); branch only on inputs and recorded step/sleep/wait
  results, with clock and random reads inside steps (`run.id()` and
  `run.started_at()` are replay-safe); unique step names and wait tokens per
  run; no `task::select!` or spawned tasks around steps — use `.timeout(..)` on
  `wait_for`.
- In-flight change matrix: adding a step runs it when reached; removing one
  ignores the recorded result; **renaming re-executes it under the new name**
  (so avoid renaming steps with side effects); changing a step's output type
  fails the run unless the stored JSON still deserialises (`#[serde(default)]`,
  `#[serde(alias)]`); rewriting the flow means a new workflow struct with the
  old one retained until runs finish.
- Testing: `#[laravel::test]` with `app: Application`; `app.workflow(Struct { .. })
  .await`; `app.travel(3.days())`; `run.advance()`; assertions include
  `assert_completed`, `assert_failed_with`, `assert_retrying`,
  `assert_step_ran`, `assert_step_not_ran`, `assert_step_tries`,
  `assert_sleeping`, `assert_waiting_for`. Steps can be stubbed by name with
  `.with_step("charge card", Receipt { .. })`.
- **Upgrades are designed to be run by an AI coding agent.** Every release ships
  version-matched docs inside the crate plus `docs/upgrade.md`, a
  release-by-release breaking-change log applied oldest to newest. New apps get
  an `upgrading-laravel-rust` Agent Skill at
  `.agents/skills/upgrading-laravel-rust/SKILL.md` that bumps the crate, migrates
  the code, and verifies Clippy and the test suite. → adopt the skill when
  `facty-serve` exists; read `docs/upgrade.md` before every bump.
- `docs/upgrade.md` already lists real migrations (for example a database-queue
  `jobs` index moving to `(queue, id)`), so the log is maintained, not a stub.

## `logos` — surveyed 2026-12-11, NOT adopted yet (under consideration)

Crate: `logos` **0.16.2**, one runtime dependency (`logos-derive`, a proc macro;
`ariadne` and `chumsky` are dev-only). Licence to be confirmed against the crate
metadata before adoption.

**Docs read: none yet.** Rule 8 requires the logos book read end to end — the
derive's requirements, the `#[token]`/`#[regex]` attributes, MSRV, and the
callback signature — before this becomes a dependency. That has not happened, so
everything below is a survey of the surface, not a decision to adopt.

Where it would earn its place, by measured concentration of hand-rolled parsing:

| crate | `Regex::new` | `chars()` / `.lines()` scans |
|---|---|---|
| `facty-gate` | 16 | 19 |
| `facty-store` | 0 | 4 |
| `facty-git` | 0 | 4 |
| `facty-bundle` | 0 | 1 |
| `facty-author` | 0 | 0 |

`facty-gate` is effectively the whole parsing surface, and it is the diff
grammar: `diff --git` headers, `@@` hunk ranges, and the three line prefixes.
That grammar is regular, and it decides R9 (*the changeset parses*) — the rule
that gates merges. A token stream would let R9 mean "the lexer reached EOF"
instead of "a hand-written bracket counter stayed at zero".

Two other candidate surfaces, both unmeasured:

- **SDLC intake** (`facty-author`): the pack-authoring dialect is parsed by hand
  today (ADR-0012). If intake grows a grammar, this is the second candidate.
- **Not JSON.** `serde_json` already gives `Deserialize` into `Manifest`,
  `Decision` and `Fact`; a lexer yields tokens and then needs a parser on top of
  them. The logos book's JSON example demonstrates the crate's expressiveness,
  not an argument against a serialiser.

### Two defects in `balance` this survey turned up

Both are independent of the complexity score and predate it.

1. **`text[i..]` mixes a char index with a byte index** (`lib.rs:186` and
   `:211`, the line-comment branches). `i` counts characters; slicing a `String`
   expects bytes. On a diff containing non-ASCII before a comment — an em-dash
   in a commit message is enough — the search for the next newline starts at the
   wrong offset, and panics outright when that index lands inside a multi-byte
   character. `balance` runs on every changeset, so this is a crash path.
2. **`block_comment: bool` cannot count nesting.** Rust block comments nest
   (`/* /* */ */`), so a nested comment leaves the scanner one level early and
   starts counting brackets that are still commented out. Raw strings
   (`r#"…"#`) are not recognised for the same class of reason.

Either defect produces a false `unparseable-changeset`, which is a false block —
the error class the roadmap's acceptance criterion exists to forbid.

## `laravel-rust` 0.3.0 — migrations, schema, models (read 2026-12-12)

The 2026-12-11 read left `migrations`, `schema`, `models` and
`model-relationships` known only by heading, and ADR-0021's schema needed them.
They ship version-matched inside the crate (`docs/*.md` in
`~/.cargo/registry/src/*/laravel-rust-0.3.0/`), which is the same text the site
renders, so these were read locally at the pinned version.

Read in full: `migrations.md`, and the sections of `schema.md`, `models.md`,
`model-relationships.md` and `queries.md` below. Read in the source, because the
docs do not cover them: `db/schema/blueprint.rs` (the column and index API),
`db/schema/inspect.rs` (`columns`, `indexes`, `foreign_keys`), `db/query.rs`
(`select_as`, `statement`), `db.rs` (`transaction`, `default_connection`).

Facts that touch our code:

- **Migrations are Rust files registered by macro.** `db::migrations!(fn
  migrations = "database/migrations")` in `src/app.rs`, plus `build.rs`
  re-running on the directory. Each file is `pub async fn migrate(tx: &mut
  Transaction<'_>) -> laravel::Result<()>`. A migration *may* run queries, which
  is how the two extensions are created.
- **`create extension` needs no superuser for a trusted extension** (ltree,
  hstore). Verified against the local Postgres 17: both created inside a
  migration transaction, in the per-test databases `refresh_database` builds.
- **The schema builder has no ltree or hstore column type.** `Type` covers
  integers, `string`/`text`, `json`/`jsonb`, `uuid`/`ulid`, `vector`, `geometry`,
  enums, timestamps. An extension type needs `alter table … add column` as raw
  SQL in the same migration, which is why `judgement_frames.slots` is added by
  hand.
- **`foreign(..).references(..)` accepts `.deferrable()`**, and Postgres is the
  only driver that honours it. That is what lets a self-referencing parent column
  be a foreign key while the tree is written in any order.
- **`#[model]` infers table, key and columns by convention** (`BlogPost` →
  `blog_posts`, the `id` field is the key, `#[key]` moves it, `#[model(table =
  "…")]` overrides). Key types: integers are database-assigned, `Uuid`/`Ulid`
  are generated, `String` must be supplied — which is what a `EXP-1`-style
  artifact id needs.
- **A model's field type set is closed**: integers, floats, `Decimal`, `bool`,
  `String`, `Vec<u8>`, `Timestamp`, `civil::*`, `Uuid`/`Ulid`, `IpAddr`,
  `Json<T>`/`serde_json::Value`, `#[derive(Enum)]`, `Vector`, `Encrypted<T>`,
  `PasswordHash`, `RememberToken`. **There is no map of strings to strings**, so
  an `hstore` column cannot be a model field. Model queries also select every
  column, so an undecodable column on the table breaks every model read of it.
  → a table carrying an extension-typed column is read with `db::FromRow` over an
  explicit column list instead.
- **Relations are attributes**: `#[belongs_to] pub user: BelongsTo<User>`,
  `#[has_many] pub posts: HasMany<Post>`, with `foreign_key`/`owner_key`
  overrides, and `BelongsTo<Option<User>>` when the key is nullable.
- **`db::transaction(async |tx| …)` makes every query-builder call inside it
  join the transaction.** So the projection writes with `create!` and `db::table`
  and still commits or rolls back as one.
- **`db::query!` binds `{name}` from scope; it rejects `?`** anywhere in the
  string, which collides with hstore's `?` existence operator. Use
  `slots->'key' is not null` instead. Trailing `name = value` bindings are not
  part of the macro; bind a local first.
- **A cast in a `UNION`'s `ORDER BY` is rejected** ("only result column names can
  be used"). Wrap the union in a subquery and order outside it — that is the
  shape `services/strategy.rs::subtree` uses.

## ltree + hstore for the intent tree (probed 2026-12-12)

Both were probed against the local cluster before the schema committed to them:

- `create index … using gist ((path::ltree))` on a `text` column is accepted, and
  `path::ltree <@ 'goal_1.opp_1'::ltree` returns the descendants — so the column
  stays text (a model read decodes it) while the query is indexed.
- `text::ltree` is immutable, which is why the expression index is allowed at all.
- ltree labels allow `[A-Za-z0-9_]`, so `OPP-1a` becomes `opp_1a`; the projection
  is the only place that rewrite happens, and a test asserts the full path.

## Rust equivalents of LangGraph / pydantic-ai / DSPy — read 2026-12-12

The first attempt at this survey is below the fold and failed: every crates.io
request returned nothing. The block lifted the same day, so the numbers here are
read from crates.io and the READMEs from GitHub, and each row names the date it
was true.

| crate | version | downloads | last release | What it is, in its own words |
|---|---|---|---|---|
| `rig` | 0.48.0-rc.1 | 326,396 | 2026-12-12 | "a harness: a Rust library for writing AI agents, and a coding agent built on top of it". One interface over 20+ providers, agents with tools, vector stores, OpenTelemetry GenAI. MIT, pre-1.0, "releases break APIs" |
| `adk-rust` | 3.0.0 | 63,554 | 2026-11-30 | An Agent Development Kit port: Gemini/OpenAI/Anthropic providers, runners, sessions, workflow agents (sequential, parallel, loop), graph workflows with checkpoints and durable resume, server, auth, eval, guardrails |
| `swiftide` | 0.34.1 | 87,090 | 2026-12-01 | Metadata only: the README at `main` 404s, so nothing about its API is claimed here |
| `dspy-rs` | 0.7.3 | 45,704 | 2025-11-14 | A DSPy port; no release for about thirteen months |
| `llm-chain` | 0.13.0 | 107,734 | 2023-11-15 | Chains and prompts; no release in three years, so it is not a candidate |
| `kalosm` | 0.4.0 | 26,622 | 2025-02-09 | Local models with agent scaffolding; about twenty-two months stale |
| `graph-flow` (`rs-graph-llm`) | 0.8.1 | 38,476 | 2026-10-21 | "A type-safe, LangGraph-inspired framework for building complex, interactive, resumable agent workflows": task orchestration, session persistence, conditional routing, human-in-the-loop pauses, and a database-backed session schema |

Read in full: `rig`'s README. Read as headings plus the quoted architecture
paragraphs: `graph-flow`, `adk-rust`. Not read: their API docs, which is the gap
that stays open (see below).

What the survey changes, applied against ADR-0026's four criteria:

1. **Deterministic replay from a disk cache.** None of them ships it. `graph-flow`
   and `adk-rust` persist *session* state (a run resumes where it stopped), which
   is durable execution, not replay: resuming continues, replaying re-decides.
   `SenseCache` remains the thing that makes a verdict free the second time.
2. **Typed output against a schema facty owns.** `rig` has typed extractors;
   that validates a JSON shape, which is the easy half. The half that matters to
   a proposal is `OstTree::add_experiment`, which refuses a slice whose measure is
   empty or whose threshold is not a comparison. No framework replaces that.
3. **Out of the verdict path.** All four are loops. ADR-0003 §1 keeps loops out of
   the verdict, so any of them could only ever fill the propose role.
4. **Win the same slice twice.** Not measured. Nothing has been run.

The one real overlap is **provider abstraction**. `facty-gate/src/sense.rs`
hardcodes `https://api.mistral.ai/v1/chat/completions` and reads the model from
`FACTY_MODEL`, so rule 11 (model-agnostic by design, provider choice is config)
is a promise the code does not keep: switching providers means editing Rust.
`rig` covers exactly that, and it is the only candidate with a release this month
and a real user base. It is also pre-1.0 with breaking releases.

So the experiment worth running is narrow: swap `sense.rs`'s single endpoint for
two providers behind one small trait of facty's own, replay the pinned corpus
through both, and see whether the verdicts differ. If they do not, the shim is
ours and stays; if a crate makes that materially cheaper to maintain, that is the
evidence an adoption decision needs. Reading `rig`'s and `graph-flow`'s API docs
is the precondition for either.

### Superseded note (kept for the record)

The survey below was attempted earlier the same day and blocked: every crates.io
request from that session failed with no response, so nothing was adopted on its
strength and ADR-0026 was written from what the tree already does.

### The blocked attempt (2026-12-12, morning)

Scheduled 2026-12-12 and **not done**: every crates.io request from this session
failed (no response, not a 4xx), so no version, download count or document for
`rig`, `swiftide`, `dspy`, `llm-chain`, `graph-flow`, `kalosm` or `adk-rust` was
verified. Nothing may be adopted on the strength of this entry.

What can be said without the docs, and is therefore all that ADR-0026 relies on:
facty already ships the two pieces those frameworks sell — a typed, cached model
call (`facty-gate/src/sense.rs`, `ureq`, cache keyed by
`sha256("<backend>|text|<prompt>")`) and a deterministic coordinator that owns the
state machine (`facty-engine`, plus the claim ledger in `facty-gate::decide`).
The loop *around* the model is a pluggable external command in both
`facty-author` and `facty run`, so neither is coupled to a framework.

Before any adoption, the plan is: read the candidate's docs at the pinned
version, then run the same slice twice — once on facty's own loop, once on the
candidate's — and compare on replayability, token cost and failure modes. A
survey from memory is not evidence.

## Portable ontology formats — read 2026-12-12

Read for the [portable ontology spike](spike-portable-ontology-format-2026-12-12.md).
Nothing adopted; this is the record of what was read so a later session does not
have to re-read it.

**Primary sources, read in full:**

- `https://ossie.apache.org/` — the project's own framing.
- `https://github.com/apache/ossie` — README, layout.
- `https://raw.githubusercontent.com/apache/ossie/main/ontology/ontology.md` — the
  ontology layer's specification: keys, concept and relationship shapes, the
  `requires`/`derived_by` SQL expression language, the `iri` escape hatch.
- `ontology/ontology.json`, `ontology/mapping.json`, `core-spec/ossie-schema.json`
  in the same repository — the JSON Schema draft (2020-12), the closed root, the
  `const` version pin, and the `annotations` bag's `additionalProperties: true`.
- `https://opensemantic.com/` — an advocacy site, footer naming Entropy Data. Its
  claim is the workflow (semantics as code, CI validates against the JSON Schemas),
  not a vocabulary.

**Crate facts, from crates.io and each repository, 2026-12-12:** `oxrdf` 0.3.6,
`oxigraph` 0.5.14, `oxjsonld` 0.2.8, `oxttl` 0.2.6 published 2026-12-09;
`sophia` 0.10.0 family 2026-05-19; `json-ld` 0.23.0, 2026-11-17; `shacl` 0.3.48,
2026-12-12; `rio_turtle` 0.8.6 is dead by its own crates.io description
("Unmaintained crate, use oxttl"); the bare `rudof` crate is stale (0.1.12,
2024-08-13) while `rudof_lib` and `rudof_cli` are alive.

**One fact worth keeping, because it is the kind that goes stale unnoticed:**
`serde_yaml` is archived. Its replacements (`serde_norway`, `serde_yaml_ng`,
`serde-saphyr`) are forks or new parsers, and none of them has been read in detail
here. That is why the spike keeps JSON as the format: the question of which YAML
parser to trust is one facty does not have to answer yet.

**What was read and disagreed with:** Ossie's own schemas say an ontology document
cannot carry a signature (closed root, no `signatures` key). Any format facty adopts
must therefore sign a *sibling* file rather than the document, which is what bundle
v2 already does.

## `cargo test --workspace` is not the gate's test command (2026-12-12)

`minijinja` (pulled in by `laravel-rust`'s view layer) enables
`serde_json/preserve_order`. Feature unification is additive and workspace-wide,
so running `cargo test --workspace` **including** `facty-serve` flips the key
order of every `serde_json::Value` in the same build, and
`crates/facty-gate/tests/decision_snapshots.rs` then fails on a diff that is only
reordering: the decisions themselves are unchanged.

This is exactly why `cargo xtask test` runs `--workspace --exclude facty-serve`,
and why the dashboard has its own command. Use those two. If a gate snapshot ever
fails on key order alone, check how the tests were invoked before touching the
snapshot.

## Process management — `process-wrap` 11.1.0 adopted 2026-12-12

`docs/research/process-management-spike.md` holds the inventory of what facty
spawns, the five failure modes (`no deadline`, no process-group kill, a timeout
that would read as a test failure, unbounded capture, and a latent stdin/stdout
write-before-read deadlock), and the candidate comparison with versions,
downloads and release dates read from crates.io.

Two facts worth keeping here because they are the kind that go stale unnoticed:
`command-group` (5.0.1, 8.9M downloads) was **superseded** — its own README now
points at `process-wrap` and says no further work will be done — and
`process-wrap` (11.1.0, 34M, released 2026-12-09) is maintained by the same
people. `wait-timeout` has 310M downloads and does not solve the problem: it
bounds the wait, not the tree.

Adoption is gated on a prototype that proves the grandchild dies and the verdict
distinguishes a timeout from a failure. Until then nothing in the tree changed.

Read in full before adopting: `process-wrap`'s README at 11.1.0 (wrappers,
frontends, platform matrix), and its `src/std/core.rs` for the accessor shapes
(`stdin()/stdout()/stderr()` hand back `&mut Option<ChildStdio>`). The `Child`
trait is not re-exported as a nameable type, which is why the helper takes the
exit status from `try_wait` instead of holding the child in a signature.

`command-group` was read too, and that is how the supersession was found.

## Rust LLM clients and orchestration — read 2026-12-12

A second pass on ADR-0026's question, wider than the first: everything in the
ecosystem that manages a model call, a structured reply, or a multi-step loop.
Figures read that day from the crates.io API (`/api/v1/crates/{name}` and
`/dependencies`), the GitHub API, docs.rs and each project's README. "Releases /
12 mo" counts semver-stable publishes.

| Crate | Latest stable | Releases / 12 mo | Non-optional deps | JSON Schema | Prompt replay | Verdict |
|---|---|---|---|---|---|---|
| `rig-core` | 0.47.2 (2026-12-02) | 25 | `schemars`, `rig-http`, no tokio | yes | no | Closest on weight, furthest on churn |
| `genai` | 0.7.7 (2026-12-03) | 18 | `reqwest`, `tokio` | yes | partial | Best client, wrong shape for us |
| `swiftide` | 0.34.1 (2026-12-01) | 3 | four internal crates | partial | no | A RAG pipeline |
| `rmcp` | 3.13.0 (2026-12-09) | 41 | `tokio`, `tokio-util` | yes | no | MCP only, not a client |
| `langchain-rust` | 8.0.0 (2026-11-03) | 6 | `reqwest`, `tokio`, `tiktoken-rs`, `scraper` | partial | in-process | Four breaking majors in one day |
| `async-openai` | 0.43.0 (2026-11-01) | 29 | `serde` only behind `byot` | yes | no | Wire types for one vendor |
| `dspy-rs` | 0.7.3 (2025-11-14) | 0 | `reqwest`, `tokio`, `arrow`, `parquet`, `foyer`, `rig-core` | no | no | Fails the maintenance bar |
| `kalosm` | 0.4.0 (2025-02-09) | 0 | `kalosm-streams` | no | no | Abandoned releases |
| `llm-chain` | 0.13.0 (2023-11-15) | 0 | `reqwest`, `tokio` | no | no | Abandoned |
| `mistralrs` | 0.8.1 (2026-04-02) | 3 | `candle-core`, `tokio` | no | no | Local inference, crates.io trailing |
| `ollama-rs` | 0.3.7 (2026-11-28) | 4 | `reqwest` | partial | no | One vendor |
| `schemars` | 1.2.3 (2026-10-12) | 4 | `dyn-clone`, `ref-cast` | *is* the generator | n/a | The one clean fit |

Three facts worth keeping, because they are the kind that go stale unnoticed:
`rig` re-split into five crates between 2026-07-19 and 2026-09-27 and carries a
1.97.1 MSRV; `langchain-rust` shipped 5.1, 6.0, 7.0 and 8.0 all on 2026-10-22;
and no crate in the table does prompt-hash replay — the property facty's cache
exists for, and the one every framework would have had to build anyway.

Decision: adopt nothing (ADR-0026, update of 2026-12-12). `schemars` 1.x is the
one addition worth reconsidering if a schema ever has to be derived from a Rust
type rather than written by hand — but note it breaks from the 0.8 line much of
the ecosystem still uses, so a stray 0.8 dependency would put two of them in the
graph.

## 2026-12-15 — `syn` 3.0.10 and `proc-macro2` 1.0.107 (the code index, stage 4)

Read from the crate source in the local registry (`~/.cargo/registry/src/…/syn-3.0.10`),
which rule 8 treats as the client source rather than as a blog post. What was read, and the
facts that touched our code:

- `src/lib.rs:1108` — `pub fn parse_file(&str) -> Result<File>`, gated on the `parsing` and
  `full` features. It strips a BOM and a shebang before parsing, which is why a file with a
  `#!` line still parses.
- `src/file.rs:80` — `File { shebang, frontmatter, attrs, items }`. `frontmatter` is new in
  syn 3 and is why a document with YAML front matter does not fail.
- `src/item.rs:34` — the `Item` variants we match: `Fn`, `Struct`, `Enum`, `Trait`, `Mod`,
  `Impl`, `Use`. `Item::Mod` with `content: None` is `mod name;`, which is Rust's import edge
  to another file and the only one that reaches a crate's own modules.
- `src/gen/visit.rs` — the generated visitor. **Two facts here changed the code.** A macro
  invocation as a statement (`assert!(x);`) is `Stmt::Macro` and reaches `visit_stmt_macro`,
  not `visit_expr_macro`; counting only the latter found 0 assertions in every test in the
  repository. And `Visit` is behind the `visit` feature, which is not in `default`.
- `proc-macro2` `Cargo.toml` — `span-locations` is the feature that makes `Span::start()`
  and `Span::end()` return `LineColumn { line, column }`, 1-based. Without it `span(sym, …)`
  is not a fact we can produce at all.

Versions: `syn` 3.0.10, `proc-macro2` 1.0.107, both already in the local registry, so the
build stays offline. Chosen over `tree-sitter` because the only language indexed so far is
Rust, and over a hand-rolled scanner because a scanner's failure mode is a *missing* symbol,
and a missing symbol reads as "nothing untested here" — the exact inference §4.7 exists to
prevent.

Measured on this repository: 134 files, all parsed, 7,104 facts, 1.2 s wall, byte-identical
across two runs. 76 imports are recorded as unresolved (item-level `use crate::Type;`, which
names an item rather than a file); they are counted rather than guessed, and a rule that
needs them treats their absence as a richness gap.

## 2026-12-15 — stage 9's blocker: `pgvector` is not installed here

Stage 9 (retrieval as a prior, ADR-0033) needs `pgvector` for kNN over settled work
products. Probed the local Postgres this repository's dashboard uses:

```
$ psql "postgres://$(whoami)@localhost/facty" -tAc "select name from pg_available_extensions"
amcheck autoinc bloom … cube dblink … earthdistance … fuzzystrmatch hstore … intarray isn
jsonb_plperl … lo ltree moddatetime … pg_trgm pgcrypto pgrowloc …
```

`vector` is absent from `pg_available_extensions`, so `CREATE EXTENSION vector` cannot
succeed and the retrieval half of the stage cannot be exercised here. Available and worth
remembering for the parts that do not need cosine distance: `pg_trgm` (near-duplicate
detection, which ADR-0033 also asks for), `ltree` (the tree paths), `cube` and
`earthdistance` (not a substitute for a vector index).

What this blocks and what it does not. Blocked: the neighbour set, the `observed` rate with
its sample, the exclusion of the case from its own neighbour set, and the replay check for
a reproduced neighbour set — every one of those is a query against a vector column. Not
blocked: the two guards that make the stage safe (`a rule that compares a similarity is
rejected`, `a neighbour set containing the case under judgement is rejected`), which are
validation over facts and need no extension. Installing the extension on the host is the
step that unblocks the rest; the roadmap's stage 9 is where it resumes.

## 2026-12-15 — `laravel-rust` 0.3.0: a test's rows are not a request's rows

Read `docs/testing.md` in the crate (sections *Refreshing the database* and *Seeding the
database*) after a feature test proved it the hard way: a `#[laravel::test]` body wrote a
projection row, the same test then asked the running app for `/reviews`, and the page said the
records had never been projected.

What the doc says, and what we measured:

```
Each test borrows a numbered copy of that database (laravel_test_1, for example) …
Each test runs in a transaction that's never committed, so its changes disappear when the
test ends.
```

Measured divergence: the transaction is bound to the connection the test body resolves
(`db::` outside a request), and a request dispatched by `app.get()` does not see its
uncommitted rows. So **database-backed page content cannot be asserted through `app.get()` in
this version.** What is assertable through a request is everything read from files or from the
application's own state; what is not is anything a projection wrote.

Consequences we adopted rather than worked around:

- the projection is proved against real rows in `crates/facty-serve/tests/projection.rs`,
  which calls the service functions directly — same database, same transaction, rows visible;
- a page test asserts only the state a request *can* be in (`tests/reviews.rs`:
  *an unprojected checkout says so instead of showing zeros*), which is also the state a page
  is in before anyone runs `cargo xtask serve sync`;
- no test asserts a count that a request would have to read from a table. A future version
  that shares the connection between the test body and the request would make those
  assertions possible; until then, writing one would be writing a test that fails for a
  reason unrelated to the code.

## 2026-12-15 — `pgvector` 0.8.0, built for Postgres 17 (stage 9 unblocked)

The blocker recorded above is lifted. Read: pgvector's `README.md` (the *Getting started*,
*Querying* and *Indexing* sections) and its `Makefile`, plus Homebrew's formula for the
version that is currently bottled.

`brew install pgvector` pours `pgvector 1.0.0`, and that bottle ships extension files for
**postgresql@18 and @19 only** — `/opt/homebrew/Cellar/pgvector/1.0.0/share/postgresql@18`.
This host runs `postgresql@17` (17.10), so `CREATE EXTENSION vector` failed with
`Could not open extension control file …/postgresql@17/extension/vector.control`. The
divergence between the bottle and the server is exactly the kind rule 8 asks to record.

Fixed by building the tag for 17 from source:

```bash
git clone --depth 1 --branch v0.8.0 https://github.com/pgvector/pgvector.git /tmp/pgvector-src
cd /tmp/pgvector-src
make PG_CONFIG=/opt/homebrew/opt/postgresql@17/bin/pg_config
make install PG_CONFIG=/opt/homebrew/opt/postgresql@17/bin/pg_config
psql "postgres://$(whoami)@localhost/facty" -c "create extension if not exists vector"
```

Two things about that command are load-bearing: `PG_CONFIG` must point at the *17*
formula, or the `.dylib` is compiled against another major's `postgres.h` and Postgres
will refuse to load it; and the extension lives outside the repository, so every machine
that runs the dashboard tests needs it too. Where it came from, and how to remove it:

- `/opt/homebrew/lib/postgresql@17/vector.dylib`
- `/opt/homebrew/share/postgresql@17/extension/vector*`

Verified live, on the database the dashboard uses:

```
$ psql "postgres://$(whoami)@localhost/facty" -tAc "select extversion from pg_extension where extname='vector'"
0.8.0
$ psql … -tAc "select '[1,2,3]'::vector <-> '[1,2,4]'::vector"
1
```

Facts that touch our code, taken from the docs and then confirmed on the server:

- `<=>` is cosine *distance* (0 for identical vectors, rising to 2), so `order by … limit k`
  is nearest-first and a smaller number is closer. The service sorts by it and never
  compares the value.
- `hnsw` indexes need `vector_cosine_ops` for `<=>`; the operator and the opclass have to
  agree or the index is silently unused. `EXPLAIN` on a three-row table shows a sequential
  scan, which is correct — the index is what makes the query scale, not what makes it
  correct.
- a vector literal is its text form, `'[0.1,0.2]'::vector`, so a column can be written
  from a string parameter without a binary protocol. That is how `retrieval::upsert` writes
  one.
- `vector(n)` fixes the width, and a distance between vectors of two different models is a
  number that means nothing — which is why the width is in the schema and the model is in
  the provenance.
- `create extension vector` is a trusted extension, so the database owner may create it
  without a superuser; the dashboard's migration does, on every test copy.
