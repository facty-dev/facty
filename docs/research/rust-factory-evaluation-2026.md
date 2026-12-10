# The Rust factory evaluation — the engine as a stateless compiler, ontology and rules as data

**Date:** 2026-12-09 · **Status:** research evaluation (PO question, pre-ADR);
second pass clears the three final-stack gates; Go compared and rejected with
reasons; **PO direction (2026-12-09): Rust is the leading candidate — adoption
gated by arm E** ·
**Companion:** [ADR-0019](../adr/0019-git-system-of-record-ladybug-query-view.md)
(the substrate decision), the
[persistence bake-off](persistence-bakeoff-2026.md) (the method),
[ADR-0003](../adr/0003-detective-dss-neurosymbolic-core.md) (the invariants).

Everything below follows rule 12: substrate and language claims are measured,
not assumed. Nothing here is adopted; the last section is the decision
procedure.

## The question

The PO's words: *"ladybugdb and our custom Python reasoning layer form an
excellent POC stack — evaluate writing the whole factory in Rust, keeping all
ontology and logic rules as data in code rather than keeping the engine in
memory. Better fit for CI/CD environments, and everything more inspectable."*

Scope read (correct it if wrong): the **engine and its immediate surfaces**
port — everything in `src/facty/` (store, engine, rules, query, sensing, CLI,
serve, MCP; 6,710 lines across 32 modules, measured). The **factory machinery
around the engine does not move**: the SDLC scripts, the Vibe profiles, the
skills, SmolVM isolation, the dashboard contract, and the signed bundles
themselves are already language-independent artifacts (JSON + Ed25519).

"Ontology and rules as data" is already true: the artifact model is JSON in
git, PR-reviewed and signed. What changes in a Rust port:

1. **The engine language** — Python (interpreter + venv baked in the image)
   becomes one static binary.
2. **The last stateful substrate dissolves** — the LadybugDB embedded view
   (session-scoped, rebuilt at open, per ADR-0019) becomes per-run, in-process
   indexes built from the committed JSON. Nothing persists between runs except
   git.
3. **The schema-ontology gets compile-time teeth** — the same Rust types that
   deserialize the artifacts generate the JSON Schema (`schemars`), so the
   ontology and the engine code cannot drift; today they meet at the pydantic
   runtime check in `schema.py`, which is the same idea with no compiler
   behind it.

## The target shape

The compiler analogy from [ONTOLOGY-LAYERS.md](../ONTOLOGY-LAYERS.md), made
literal — the engine becomes `rustc` for evidence:

```
evidence + signed pack          facty-rs (ONE static binary)        verdict + trace
(JSON files, git branch)  ──▶   schema gate → chain → prune   ──▶  (JSON, committed
facts carry confidence          → rank → verdict                      back to the branch)
source spans, never re-scored   (rules = data; engine = pure         + Turn doc = the
                                function over a directory)           replay handle
```

Every run is a cold compile: load the branch's JSON, build indexes in memory,
chain, prune, rank, commit. No resident process, no database to boot or
migrate, no interpreter. Replay is `facty-rs run` on the same commit — same
binary, same input, byte-identical output.

## What the Rust-AI community has settled on (live-verified 2026-12-09)

Method: every version below was read from the crates.io API and GitHub API on
2026-12-09 (the numbers are primary-source). None of these crates has been
read end-to-end yet — rule 8's documentation obligation applies per crate at
adoption time, into the deps-log. Downloads are cumulative; the point is
adoption, not ranking.

| Layer | Today (Python) | Rust, settled | Live facts (2026-12-09) |
|---|---|---|---|
| LLM client / sensing | pydantic-ai 2.63 (typed output, `mistral:` provider, disk cache) | **genai** — thin multi-provider client; **rig** if a fuller framework is ever needed | genai 0.8.0-alpha.1, 748k dl, 967★; providers include `mistral::` (its README maps `mistral::mistral-large-4`, our exact model) and `zai::`; Gemini/OpenAI structured output via JSON schema; OpenTelemetry GenAI conventions behind a feature flag. rig-core 0.47.2, 5.3M dl, 9,417★, pushed today — "the most complete Rust agent framework" (Encore's phrase) with structured extraction |
| MCP server | hand-rolled stdlib JSON-RPC (deps-log, spec 2025-06-18) | **rmcp** — the official Rust SDK | rmcp 3.13.0, **62M downloads**, modelcontextprotocol/rust-sdk, 4,212★, updated today. Our stdlib server exists because nothing depended on us; in Rust the official SDK removes that code |
| Local open-weight inference | planned (rule 11: BYO weights first-class) | **mistral.rs** — Rust inference engine, Mistral-model-aligned | mistralrs 0.8.1 (SDK crate); project 7,923★, pushed this week; OpenAI-compatible server, GGUF/ISQ quantization, multimodal. The natural in-VM serving path for rule 11 |
| Git store | git CLI via subprocess in store.py (ADR-0019) + LadybugDB view | **gitoxide** (pure Rust) or **git2** (libgit2) | gix 0.91.0, 61.5M dl, 12,212★, Apache-2.0, active; git2 0.22.0-rc.1, 133.6M dl. Watch item: Jujutsu (colocated, Rust) if the branching model ever wants first-class conflicts |
| Rules / derivation chaining | rules.py → forward/backward chaining in Python | hand-rolled typed indexes first; **ascent** / **crepe** (Datalog) if packs want recursive rules; **scryer-prolog** reopens the ADR-0012 dialect question | ascent 0.8.1 (Aug 2026), active; crepe 0.2.0 (Dec 2025) — stable but quiet; scryer-prolog 0.10.0, 2,484★, active, a modern Prolog written in Rust: the ADR-0012 dialect would no longer need an external `swipl` |
| Constraint solving | constraint layer in engine.py | plain Rust guards first; **z3** (SMT) / **egg** (e-graphs) only where packs demand them | z3 0.25.0, 2.8M dl; egg 0.11.0, 4.5M dl. Same rule as today: adopt only where a pack needs them |
| Artifact schema / ontology | pydantic models in schema.py, enforced at ops boundary | **serde** + **schemars** (JSON Schema generated from the engine's own types) | schemars 1.2.3, 752M dl. Single source of truth compiles into the binary |
| Byte-identical replay | sorted-key JSON discipline in engine.py | **serde_jcs** (RFC 8785 canonical JSON) + `BTreeMap` | serde_jcs 0.4.0, 7.9M dl, updated Nov 2026. Determinism stops being a discipline and becomes the serializer's contract |
| Signatures / trust spine | Ed25519 via `cryptography` (ADR-0006) | **ed25519-dalek** | 3.0.0, 313M dl. Signature format unchanged — bundles verify identically |
| Export encryption | Fernet via `cryptography` | **age** (or RustCrypto AES-GCM); the `fernet` crate exists but is stale (0.2.2, 2024) | age 0.13.0, 9.7M dl, updated this month. Migration needs a one-time re-encrypt or a compat read — open question below |
| HTTP gateway + SSE | serve.py (stdlib, SSE watch) | **axum** | 0.8.9, 662M dl — the default choice across the Rust community |
| CLI | typer | **clap** (derive) | 4.6.10, 1.45B dl. `reasons.py` (slugs + plain-language titles) ports as data, unchanged |
| Terminal UI (optional) | none | **ratatui** | 0.30.2, 81M dl, 23.5k★ — if the CLI ever grows a live dashboard |
| Tests / verdict replay | pytest + selftest asserts | **cargo-nextest** + **insta** (snapshot = PR-visible verdict diff) | nextest 0.9.152, 14.6M dl; insta 1.49.0, 146M dl |
| Supply chain | uv lock + gate | **cargo-deny**, **cargo-vet**, **cargo-audit**, **cargo-zigbuild** (static musl binary) | all active Nov–Dec 2026. cargo-vet (Mozilla's audit format) matches the signed-bundle posture: provenance is a first-class artifact |
| Observability | stderr + JSONL metrics; opt-in Logfire/OTel | **tracing** + **opentelemetry** (GenAI conventions) | tracing 0.1.44, 1.17B dl; opentelemetry 0.33.1. genai and rig both speak the OTel GenAI conventions |
| Calibration / metrics | calibrate.py, plain Python | **polars** (Rust-native DataFrames) | 0.55.2, 18.8M dl — false-positive-rate math over merged-PR history, no pandas |
| Document evidence parsing | pypdf, python-docx, openpyxl, extract-msg | **calamine** (xlsx/ods), pdf-extract, zip+quick-xml for .docx | calamine 0.40.0, 22.5M dl — solid and active. pdf-extract 0.12.1 active, quality vs pypdf unmeasured. **.msg (OLE) has no established Rust reader** — the least mature corner of the port, see risks |

## The frontend question

The PO asked what the community has settled on for frontend stack. The Rust
community itself is split between two poles, and neither pole decides this
question:

- **Server-rendered, no WASM** — the 2026 trend. **Topcoat** (announced by the
  Tokio team, 2026-07-22): entirely server-rendered, reactivity via "reactive
  instructions" metadata "similar in idea to HTMX". Plus the long-standing
  consensus pattern: askama/maud templates + htmx ("less code, faster, easier
  to debug" — the recurring r/rust advice).
- **WASM SPA** — **Leptos** (0.9.0-rc2, 21.6k★), **Dioxus** (0.8.0-alpha.4,
  40.1k★), **Yew** (0.23.0, 32.9k★). All three are active; none is a
  consensus winner.

**Recommendation: change nothing.** ADR-0022's React SPA stands, for the same
reasons it was accepted: agent-buildability (the best-covered frontend surface
in model training data), the mature dashboard libraries, and ADR-0020's
rule that the ops registry is the contract and the UI is a thin client of
the gateway. The UI cannot see the engine's language,
so the port costs it nothing. The Rust-native options are recorded for the
next dashboard rebuild; Topcoat in particular matches the dashboard's shape
(read-mostly, server-rendered, zero runtime egress, no node in the runtime
image).

## The AI Engineer community read (ai.engineer, World's Fair 2026)

The World's Fair ran June 29 – July 2 at Moscone West (568 sessions; the
Code Summit followed Nov 10–12). The pattern set the Fair settled on is the
one facty was built against. Recorded here as external validation of the
architecture; it changes no decisions:

1. **Harness engineering over agent autonomy.** The recap trend: "building
   agents" gave way to "engineering the harnesses and loops around them";
   "loop engineering" is the human control layer; complete autonomy is
   "unreliable and undesirable." That is ADR-0003's separation, stated by a
   conference program.
2. **Verification is the open problem.** From the Zed interview (WorkOS, at
   the Fair): *"What would change his mind is better verification"* — tools
   for whether a change performs well after merge, whether it is correct,
   whether it causes regressions. That sentence is facty's review gate;
   hearing it from an editor maker that ships its own agent is the demand
   signal.
3. **"Skills" as portable, declarative knowledge units** that reduce
   orchestration code — the community's name for what facty ships as signed
   bundles (knowledge packs; ADR-0006). The marketplace-as-namespace-over-
   manifests line in AGENTS.md anticipated this shape.
4. **Software factories went mainstream, with a curriculum.** The Fair's
   Software Factories track now has an AI Engineer knowledge-library entry
   (`ai.engineer/topics/software-factories`): 82 matching talks, a curated
   path through Reyes, Lloyd, Tížková, Horthy and Uber, and its own
   definitions of *harness* and *gate* as the stage primitives. Two
   practices are worth importing: assessment independence stated as a rule
   (a reviewer sharing the implementer's assumptions is not a check), and
   *holdout* discipline for process changes — once a score has influenced
   the next prompt or rule choice, those cases are contaminated, so keep
   fresh cases reserved for the next comparison. The second one applies
   directly to calibrate.
5. **The git debate is live, and facty sits on the measured side of it.**
   Zed's Fair talk "Git Isn't The Solution Anymore" and the Delta beta
   (file-system ops + keystrokes in a CRDT; PRs disabled on Zed's own
   codebase, shared threads instead) argue that agent work happens upstream
   of the commit and git never sees it. But note what Goel actually said:
   *"You still need to track how a file changed over time, and you still
   need a place to say this is the version I'm shipping. The problem is
   what happens upstream of that."* And OpenAI's Pando (cited in ADR-0019)
   chose git-native at the largest agent scale. The two positions agree
   more than the talk title suggests: capture the journey *and* keep
   verifiable shipped state. Facty already does the first half with Turn
   docs (every agent step commits) and bet on the second half with
   ADR-0019. If the industry's review unit shifts from PR to thread, the
   gate follows the ops registry contract: the verdict function is
   substrate-agnostic by the bake-off's parity proof.

One more signal for the port itself, from the Topcoat announcement (Tokio
blog): *"AI erases learning barriers and productivity gaps. The difference in
time it takes a modern coding AI tool to build something is primarily a
factor of the available set of libraries and not the programming language."*
That is ADR-0022's agent-buildability argument, generalized to the backend.
Rust's library set for our layers (table above) is now complete enough that
the port is a normal coding-agent task, not a research project. Encore's
survey adds the honest counterweight: "the ecosystem is smaller than
Python's, so expect to write more glue code," and 38% of Rust survey
respondents already use it for most of their work coding.

## CI/CD fit — the PO's first hypothesis, examined

What the static binary buys in CI:

- **No services in the job.** Today's gate boots git + the embedded view;
  the Rust arm is a process over a directory. No database migration, no
  virtualenv sync, no interpreter warm-up. Cold start is the bake-off's
  headline metric.
- **Hermetic and cacheable by content.** `cargo build` with a lockfile is
  reproducible; crates.io is needed at image-build time only, never at
  runtime. The SmolVM runtime image shrinks to: one musl-static binary,
  `web/dist`, git. The egress allow-list does not grow.
- **Verdict diffs become PR artifacts.** insta snapshots turn a verdict
  change into a reviewable diff — a pack or ontology edit shows exactly
  which verdict lines moved, the way compiler output reviews a semantic
  change. This is the "behaviour diff" idea from
  [landscape-2026.md](landscape-2026.md), nearly free under replay.
- **Supply chain matches the trust spine.** cargo-vet records audits as
  first-class artifacts; cargo-deny enforces license/advisory policy in CI.
  The repo already runs an append-only audit trail; this extends the same
  posture to dependencies.

The determinism invariant survives unchanged and gets simpler to enforce:
serde_jcs + `BTreeMap` make canonical output the serializer's default, and
the no-LLM/no-clock/no-randomness rule ports as code review plus the same
selftest assertion. One honest caveat: byte-identical replay is guaranteed
*within* one engine build; during migration, Python and Rust engines are
compared semantically (winner, scores, pruned set, trace shape), not
byte-for-byte — floats and map ordering differ across runtimes.

## Inspectability — the second hypothesis, examined

- Everything a human inspects is a file diff plus a compiler's output. The
  engine has no state to ask about: `facty-rs explain <case>` reads the
  branch and prints the trace; there is no second place state could hide.
- The artifact model becomes types the compiler proves: every artifact
  shape is checked at deserialize time, and schemars emits the JSON Schema
  from the same definitions — the ontology cannot drift from the code that
  enforces it.
- `rustc` replaces a class of runtime errors with build failures; the
  selftest keeps asserting the semantic guarantees that types cannot express
  (byte-identical replay, verdict correctness vs `expected.md`).
- The audit trail does not move: git commits + Turn docs + `.agentic/
  audit.jsonl` are all language-independent already.

## Costs and risks (the honest list)

1. **A real port.** 6,710 lines / 33 modules, but not all of it is ported:
   the WOQL/Cypher glue (`woql.py`, `woql_eval.py`, `woql2cypher.py`,
   `client.py`, ~550 lines) dissolves with the substrate rather than
   translating. The core port is the engine loop, the artifact model, the
   store ops, and the surfaces.
2. **Evidence parsing is the least mature corner.** calamine covers
   spreadsheets well; PDF text extraction needs measuring against pypdf on
   real fixtures; .docx is zip + XML (small, ownable); Outlook `.msg` (OLE
   compound files) has no established Rust reader — either a deliberate
   format-support decision or a small parsing sidecar for rare formats.
3. **Pre-1.0 churn at the LLM edge.** genai 0.8-alpha, rig 0.47, swiftide
   0.34 — all pre-1.0 and moving. Same mitigation as pydantic-ai today:
   pin versions, keep the client behind the sensing trait, replay from the
   disk cache in CI.
4. **The LLM query surface must re-earn its keep.** ADR-0019's pilot found
   Cypher beat WOQL for LLM reads (1/5 vs 0/5, small n). Dropping the
   embedded graph DB removes Cypher; the replacement read surface (a typed
   JSON query dialect, Datalog-shaped or jq-shaped, over the ops gateway)
   must rerun the affordance experiment before we believe it.
5. **Dual-engine maintenance during migration.** Both engines stay green on
   `selftest` until the last bundle cutover — the same ratchet ADR-0019 used
   for the substrate.
6. **More glue code, faster-moving crates** (Encore's caveat, quoted
   above). Mitigated by the table: every layer has a settled crate; none
   of them is exotic.

## Second pass: Rust as the final stack — three gates

The PO set three conditions for evaluating Rust as the final stack: forward
and backward chaining, constraint solving, and a clear full-stack convention
set including the frontend. Each is checked below against live sources
(2026-12-09). These are feasibility gates; adoption still runs through arm E.

### The trend behind the question

The claim that Rust is becoming the default language for the deterministic
layer under LLMs now has hard numbers:

| Project | What it is | Rust proof (2026-12-09) |
|---|---|---|
| openai/codex | OpenAI's coding agent CLI, rewritten from TypeScript/Node to Rust (2025-06) | 137,768★, language Rust, pushed today |
| astral-sh/uv | the Python package manager | 93,149★, Rust |
| astral-sh/ruff | the Python linter and formatter | 51,907★, Rust |
| rmcp | the official MCP SDK | 62M downloads |
| mistral.rs | local open-weight inference | 7,923★, Rust |

OSS Insight's 2026 survey measures the acceleration: Rust AI tools that
averaged 25 stars/day in 2023–2024 average 404 stars/day in 2026, a 16x
increase. The mechanism is the one the PO names: an install-free static
binary, OS-level sandboxing, and a compiler that rejects classes of errors
before anything runs — properties an LLM cannot supply to its own output.
The strongest form of "the compiler as verifier" is the Verus line, where
LLMs generate Rust proofs checked by a deterministic kernel (AutoVerus,
2409.13082; KVerus, 2605.03822; arXiv 2603.18334); Verus itself is 4,081★
and active.

Calibration: the trend is strongest in the tooling layer — harnesses,
executors, sandboxes, CLIs — not in model training or prompting. Rust is not
replacing Python where models live; it is replacing Python and TypeScript
where models are supervised and their output checked. Facty's engine is
exactly such a checker.

### Gate 1 — forward and backward chaining, and constraint solving

Verdict: satisfied, with two honest gaps that do not touch facty's rule
model.

The baseline port is a hand-rolled typed fixpoint over sorted facts — the
same algorithm as `engine.py` and `rules.py` (498 lines together, measured),
no new dependency. Where packs want declarative rules, the Rust symbolic
ecosystem covers both directions:

| Need | Rust | Status (2026-12-09) |
|---|---|---|
| Forward chaining (Datalog), embedded in Rust | **ascent** 0.8.1 | active Aug 2026, 1M dl |
| Compiled stratified Datalog | **crepe** 0.2.0 | quiet since Dec 2025, 537★ |
| Datalog with existential rules and RDF/SPARQL datatypes | **Nemo** (TU Dresden) | 322★, active Dec 2026, Apache-2.0 |
| Lightweight Datalog (the rustc lineage) | **datafrog** (rust-lang) | 916★, active Oct 2026 |
| Backward chaining (SLD resolution) | **scryer-prolog** 0.10.0, WAM-based ISO Prolog | 2,484★, active Nov 2026 |
| SMT constraints | **z3** 0.25.0 | 2.8M dl, active Nov 2026 |
| Linear and mixed-integer programming | **good_lp** 1.16.0 + **HiGHS** 2.4.0 bindings | active Dec 2026 / Jul 2026 |
| Equality saturation | **egglog** 3.0.0 | active Aug 2026 |

The gaps: there is no mature CLIPS-class production-rule engine (the `rete`
crate is a 2020 placeholder, `holmes` dates from 2017, `rule-engine` is an
MQTT stream engine) and no pure-Rust OWL DL reasoner. Neither matters here:
the rules are facty's own JSON artifact model, not Drools or OWL, and the
fixpoint is small. Scryer also makes ADR-0012's Prolog dialect an in-process
library instead of a shell-out to `swipl`.

### Gate 2 — ontology and artifacts as data, persisted within pipelines

Verdict: satisfied; this is ADR-0019 restated with Rust as the
implementation language.

- **Typed artifacts.** serde + schemars generate the JSON Schema from the
  engine's own types, so the artifact model compiles into the binary;
  artifacts stay JSON files committed to the branch at every turn.
- **Identity and provenance.** blake3/sha2 digests plus Ed25519 signatures
  give each artifact an identity; SLSA-style build provenance and
  traceability — the vocabulary the AI Engineer software-factories hub
  standardizes — map onto the same commits. The hub's test is the one to
  borrow: a receiver must be able to tell which artifact a report belongs to.
- **Pipelines as data.** The signed Pipeline/Step docs are executable step
  configs; the data world's emerging equivalent is the executable data
  contract (ODCS YAML moving between git review, engine tests and artifact
  generation). The engine is the runner. When the factory needs container
  pipelines, Dagger ships a Rust SDK; when long-running turns need
  crash-resume, Restate ships a Rust SDK (durable execution, 4,805★, active).
- **Incremental derivations.** dbsp 0.395.0 (Feldera's DBSP) gives
  incremental view maintenance in Rust — the principled form of "recompute
  only what the new fact touches", if the ratchet ever wants it.

### Gate 3 — full-stack conventions, including the frontend

Verdict: satisfied. The conventions are documented and stable enough to
write down as the stack's rules.

| Layer | Convention | Crate / version |
|---|---|---|
| Workspace | one cargo workspace, crates split by role (model · engine · cli · serve · mcp · web) | cargo |
| Shared contract | one struct set → JSON Schema, TypeScript bindings, OpenAPI | schemars 1.2.3, **ts-rs** 12.0.1 (27.8M dl), **utoipa** 6.0.0 (73M dl) |
| HTTP + SSE | axum + tower | 0.8.9 / 0.5.3 |
| CLI | clap derive | 4.6.10 |
| TUI (optional) | ratatui | 0.30.2 |
| Errors | thiserror at layer boundaries, anyhow at the edges | 2.0.21 (2.07B dl) |
| Postgres (ADR-0021 tier) | sqlx | 0.9.1 (213M dl) |
| Tests | nextest + insta + proptest; coverage with llvm-cov | 0.9.152 / 1.49.0 / 1.12.0 / 0.9.4 |
| Release | cargo-dist; static musl binary | 0.34.0 |
| Supply chain | cargo-deny, cargo-vet, cargo-audit | active Nov–Dec 2026 |
| Frontend, React path (ADR-0022) | keep the SPA; ts-rs emits the TS types from the Rust contract | — |
| Frontend, Rust path | **Topcoat** 0.12.1, server-rendered, no WASM, no node in the image | Topcoat (Tokio team) |
| Frontend, WASM SPA path | Leptos 0.9-rc + axum (the documented pairing) | 21.6k★ |

The frontend needs no decision now: the React SPA is typed from the Rust
contract via ts-rs, so the port cannot break it. If the dashboard rebuild
wants all-Rust, Topcoat is the shortest path — server-rendered HTML, no
WASM, matching the read-mostly dashboard and the zero-runtime-egress image.

### Reading the three gates together

All three clear on paper. The two symbolic gaps (no RETE crate, no Rust OWL
reasoner) sit outside facty's rule model, and the frontend decision is
reversible by contract. That leaves engineering risk, which arm E measures:
Rust is a credible final stack for the engine and its surfaces, with the
React UI unchanged until the dashboard rebuild.

## Why not Go? (the counter-evaluation)

Go clears two of the three gates and misses one, and it loses on the axis
that motivated the evaluation. Its ecosystem was checked live the same way as
Rust's (2026-12-09).

### Where Go wins

- **Build speed and developer velocity.** A full build and test cycle in
  seconds, with gofmt, go vet and go test built in. The 2026 benchmark
  comparisons say it plainly: "Go wins developer velocity, deployment story,
  and the mental overhead of shipping something that has to be read by a
  rotating team."
- **Deployment defaults.** `CGO_ENABLED=0` static binaries and
  cross-compilation for every target, with no musl toolchain dance.
- **Supply chain.** go.sum plus the checksum database (a global transparency
  log) out of the box, govulncheck official, and the Sigstore/cosign/SLSA
  tooling itself is written in Go. Arguably the best supply-chain defaults of
  any language.
- **Standard library.** net/http is production-grade, crypto/ed25519 means
  bundle signatures need no dependency, encoding/json sorts map keys, and
  `embed` bakes the web assets into the binary.
- **Go-first infrastructure.** Ollama, LocalAI, Dagger, Temporal, Kubernetes,
  Terraform. A factory that later orchestrates containers in Go joins that
  world natively.
- **Official AI SDKs.** modelcontextprotocol/go-sdk (5,460★, updated today),
  openai-go (3,563★), anthropic-sdk-go (1,266★), go-genai (1,217★); agent
  frameworks eino (13,809★) and langchaingo (9,813★).
- **A real symbolic toolkit.** google/mangle (3,008★) is Google's Datalog
  with aggregation, function calls and optional type checking, embeddable as
  a Go library; OPA/Rego (12,576★) is Datalog-derived and runs at cloud
  policy scale; CEL (cel-go, 3,173★) covers deterministic expressions.
  Backward chaining exists (ichiban/prolog, 742★) and RETE has a small engine
  (grule, 2,541★, last push Feb 2026).

### The comparison

| Axis | Rust | Go |
|---|---|---|
| Artifact model in the type system | enums/ADTs, exhaustive match, no null; missing field = deserialization error | structs only, no sum types, no exhaustive switch; missing field = silent zero value |
| Forward chaining | ascent, crepe, Nemo, datafrog | Mangle, OPA/Rego, CEL |
| Backward chaining | scryer-prolog (2,484★, ISO conformance) | ichiban/prolog (742★) |
| Constraints | z3 0.25, good_lp + HiGHS, egglog | OR-Tools "not planned"; Z3 via stale cgo wrappers; no MILP modeler |
| Schema derivation | schemars derives from the types | struct tags + a validator library |
| Determinism | BTreeMap + serde_jcs by contract | map iteration randomized by design; sort at every boundary |
| Pipelines | Dagger and Restate Rust SDKs, dbsp | Dagger and Temporal are Go-first |
| Full-stack | axum + Topcoat/Leptos + ts-rs/utoipa | net/http + templ (10,624★) + htmx/Datastar (5,311★) + huma + tygo (943★) |
| CI build | cargo, slower cold builds | fastest builds, trivial static binaries |
| Supply chain | cargo-deny, cargo-vet | sumdb, govulncheck, Sigstore |
| Agent-tooling wave | Codex CLI, uv, ruff, rmcp | Ollama, Dagger, Temporal (the infrastructure layer) |

### The gate Go misses

Constraints. Google answered the Go-binding request with "not planned for
the foreseeable future" (google/or-tools#953); what exists is WIP wrappers
(gonzojive/or-tools-go) and a small cgo wrapper (bpowers/ortools). Z3 has Go
bindings, but the maintained ones (mitchellh/go-z3, aclements/go-z3) date
from 2018–2020 and need cgo. There is no good_lp-class MILP modeler in Go.
Of the PO's three conditions, this is the one Go does not clear natively:
SMT or MILP in Go means a sidecar or an unmaintained cgo binding. Facty's
current constraint layer is simple guards, so the gap is deferrable — but
"expensive to add later" is the wrong property for a final stack.

### The type system, and what the port is for

The compiler-as-verifier property is weakest exactly where facty needs it,
in the artifact model and the rule interpreter:

| Facty shape | Rust | Go |
|---|---|---|
| exactly one of `valueString` / `valueBool` / `valueNum` | enum with exhaustive match | struct with three pointers plus a runtime validator |
| missing required field | deserialization error | silent zero value |
| rule condition dispatch | exhaustive match; a new variant is a build failure | switch with a default |
| null | no such value | nil pointers and nil interfaces |
| artifact schema | derived from the types (schemars) | struct tags plus a validator library |

Go's minimal type system is why its code is fast to read and write; it is
also why it cannot be the static verifier the premise asks for. The 2026
tradeoff writing reaches the same conclusion from benchmarks: Go for
operational speed and distributed services, Rust for correctness-heavy
components where the compiler has to be the last reviewer.

### Verdict

Go is the right answer to "run this factory as a service with the least
operational friction." Rust is the right answer to "the compiler verifies
the artifact and ontology model." The evaluation keeps Rust because the
second sentence is the premise, and because the one gate Go misses is one of
the three the PO named. Go stays a legitimate choice for the orchestration
tier around the engine if a hosted service appears, since Dagger and
Temporal are Go-first: a split of "Rust engine, Go plumbing" is a future
shape, not a contradiction. On the frontend the languages do not separate —
templ + htmx/Datastar is a mature server-rendered convention, arguably
simpler than Topcoat, and tygo covers the TypeScript-binding path.

## The measured path (arm E of the bake-off)

In the bake-off tradition: same corpora, same expected verdicts, vary the
engine — the three feasibility gates above clear on paper, so this is the
remaining decision procedure. The Rust arm changes two things at once
(language, and the removal of the query view) — the view removal rests on the
earlier bake-off's own numbers (the 10-fact pilot: 0.16s embedded view, 0.03s
Postgres; the 10k-fact bulk load: ~8s into LadybugDB). An in-process Rust
index over committed JSON should land well under both; measured, not assumed.

| Corpus (unchanged) | What it proves for arm E |
|---|---|
| epli canonical case (10 facts, 5 rules, the chained derivation) | chain fidelity vs the reference, adapter LOC |
| 10k-fact big case | index build + verdict wall-clock at scale |
| 147-case slim gate corpus + 4-case experiment pilot | gate parity: identical verdicts on every labeled case |

Metrics: cold-start wall-clock (hermetic, no services), peak memory, verdict
parity (semantic during migration; byte-identical within-engine after
cutover), sensing parity under `FACTY_SENSE=cache` (same prompts, same JSON
schema, same committed facts), LOC, static binary size, `selftest` green.

**Decision rule:** adopt only if verdict parity holds across all three
corpora *and* CI cold start measurably improves *and* no capability regresses
(sign/verify, export encryption, MCP parity registry, SSE watch, schema-gated
writes, feedback channel). Otherwise the honest output of this evaluation is
a recorded negative result and the Python engine stays.

**If adopted, the migration is a program of PRs** (ADR-0019's shape):
artifact model (serde + schemars) → engine core → store ops on gitoxide/git2
→ selftest parity per bundle with both engines green → surfaces (CLI, serve,
MCP on rmcp) → sensing (genai) → per-bundle cutover → delete the Python
engine when every bundle replays. Each crate used gets its rule-8 deps-log
entry before the first line builds on it.

**Slice 1 landed (2026-12-09).** The cleanroom workspace in `rust/` replays
all seven signed bundles to their expected verdicts — derived sets, pruned
hypotheses, ranking scores within 0.001, recommended tests, the phase-2
drops, and a determinism replay — asserted by `cargo test`
(`rust/crates/facty-cli/tests/selftest.rs`). The release binary is 1.6 MB and
the seven-bundle selftest runs under the 10 ms resolution of `/usr/bin/time`
on this host. Not yet ported: case and branch ops, sensing, serve/MCP, and
the ops registry; the signed-bundle gate, the artifact model, the engine and
the acceptance contract are the slice that proves the shape.

**Slice 2 landed (2026-12-09).** The store layer now runs on git in Rust:
`facty-rs store init` creates the repository, `case create` verifies a signed
bundle and opens a `case/<id>` branch with a worktree, `case add-facts`
commits evidence, and `case run` commits facts, derivations, open questions
and the verdict — replay is checkout, a re-run of the same phase is
byte-identical, and a tampered bundle is refused before anything is written
(asserted end to end in `rust/crates/facty-cli/tests/case_store.rs`). Case
state lives where ADR-0019 says it does:
`cases/<id>/{case,facts,derivations,questions}.json`, `pack/*.json`,
`verdicts/<phase>.json`, on the branch.

**Target repos are first-class (2026-12-09).** The factory also manipulates
git on repos it does not own: `facty-rs target worktree|branch|changed|merge`
resolves refs, opens detached worktrees per analysis, creates branches for
arms, lists the merge-base changeset, and simulates merges locally. The
safety boundary: nothing in the engine pushes, fetches or writes tracked
files in a target; factory state lives under `<repo>/.facty/`, excluded
through the clone-local `.git/info/exclude`, so the target's `git status`
stays clean; merges run on a clean tree and only move local refs — the real
auto-merge remains the GitHub API path (ADR-0018's harness hook). This is
also the benchmark's arm mechanism: each arm is a branch plus worktree on
the target clone, and the merge decision is a git operation the gate judges.

**Slice 3 landed (2026-12-09).** The review gate's mechanical core is ported
to Rust (`facty-gate`): R9 changeset well-formedness, the config-only
exemption, R1 hollow-test detection, the checks list and the verdict
envelope, behind `facty-rs gate <case> --ontology <file> --mechanical-only`.
Parity with `gate_decision(..., mechanical_only=True)` is exact on two
corpora: 30/30 cases on the bench's express repo and 6/6 on the repo's own
gate corpus (same verdict, reasons and summary; key order aside). The Rust
bench harness also lands (`facty-bench/rust`, `bench-rs`) with the same
scoring shape as the Python bench; on the mechanical rung it reports 6/30
with 24 abstentions and 10 misses — the keyless mode's honest ceiling, and
why the sensed claims (R5) are the next slice.

**Sensed path landed and measured (2026-12-09).** R5 is ported with cache
replay (byte-identical prompts; key `sha256("pydantic|text|<prompt>")[:16]`),
and the cache was re-sensed live on the express corpus with the adversary's
own model (`zai-glm-5-3`). Full-gate parity is now **30/30** — same verdict,
reasons and summary as the Python gate — after fixing one real divergence:
Python's `read_text()` normalizes CRLF, Rust's did not, and the prompt hash
encodes the bytes. The first head-to-head, same 30 cases and labels:

| Arm | Correct | False blocks | Catch | Reason exact | Tokens |
|---|---|---|---|---|---|
| **F_rs (full gate, replayed)** | **30/30** | **0** | 10/10 | **10/10** | 0 (≤2 narrow calls live) |
| A_one_shot (naive judge) | 16/30 | 14 (over-block 0.583) | 10/10 | 3/10 | 203,094 |

The naive judge catches every problem by blocking 14 good changesets — the
uninstall profile the earlier bench measured. The gate blocks exactly the 10
R4 mutants and nothing else, and names R4 on all ten (the Python arm's slug
map said R5; the Rust harness uses the rule vocabulary). Remaining before
auto-merge on facty itself: repeat the head-to-head on the other corpora
(nest, fastapi, django, jquery, kubernetes) with one bounded re-sense each,
and calibrate over facty's own merged PRs — zero false rejections is the
precondition.

**Cold start is the product bar (PO, 2026-12-09).** A developer who has never
used facty installs it and applies it to their own repo; there is no
pre-existing ruleset, so it must self-construct and work out of the box. The
pipeline that follows: sense the repo (tree, tests, config, CONTRIBUTING,
history) into an ontology → seed rules from the quoted conventions → build
the corpus from the repo's own merged PRs (presumptively ready) plus
construction-true mutants → run the author loop until zero false rejections →
freeze and sign the bundle → gate new PRs with the same engine. The author
loop has landed (`facty author loop`): proposer command, schema gate,
deterministic engine replay, structured failures per axis (schema, derived,
pruned, ranking, rec, winner), attempt logs, proposer timeout. The comparison
it enables is the honest one: **F_author** (blind init on a repo, then
steady-state ≤2 calls per case) against a naive same-model agent with
standard tools (pays every case), measured on the same corpus — bootstrap
cost and steady-state cost reported separately.

First live bootstrap attempt (2026-12-09): a real pack with one rule removed,
four attempts, `zai-glm-5-3`. It did not converge, and the failures are
instructive: the model authored `cmp: "<="` (SQL habit; now rejected at the
schema gate instead of silently matching nothing), added a premise no fact
supports, and the engine's failure ("missing d3, d4") could not say *which*
condition of the near-miss rule never matched. Near-miss diagnostics — per
condition, how many facts matched — are the next engine feature; the loop
itself behaved exactly as designed (structured failures each round, proposer
timeout enforced, every attempt on disk).

**Observation first, packs later (PO, 2026-12-09).** During cold start the
pack is downstream of observation: the system reads the repo (tree, history,
PR evidence, tests, conventions) and lets the sensed observations drive the
ontology and rules, because there is nothing accurate to freeze yet. Packs
govern steady state, once a repo is running on the factory.

The first observation rung has landed: `facty-rs ontology induce` walks the
repo tree and derives the ontology mechanically — source roots (brace-joined
when a repo has several, e.g. `{rust,src,web}/**`), the test tree, the
dominant language, the assertion vocabulary, and the config set including
root-level files the matcher needs named literally. The cold-start test
asserts the induced ontology reproduces the hand-authored gate decisions on
the repo's own corpus, 6/6, with no `.facty/ontologies` file and no research
step (`rust/crates/facty-gate/tests/cold_start.rs`). Near-miss diagnostics
also landed: the loop now says `cond[2] matter/smallClaimsOK matched 0
fact(s)`, not just "missing d3". The live author demo still has not
converged: proposer calls hit the 120 s timeout and the model keeps missing
the premise shape. The next move is the one the PO's guidance implies — more
structured sensing calls per loop (a per-rule repair call that sees the
observed facts and the near-miss counts), not a bigger single prompt.

**Cold start converged (2026-12-09, `deepseek-v4-1-flash-1017`, max
thinking).** The author loop accepted on attempt 2 of 5: attempt 1's feedback
("missing d3, d4" plus `cond[2] matter/smallClaimsOK matched 0 facts`)
produced the missing rule; the engine validated it and the pack replayed to
the expected verdict. One diagnostics bug fell out and is fixed: rules whose
actions are only `raise`/`open` were counted as "never fired" because they
produce no derivation — the loop now uses whether the conditions matched.
The honest caveat: the authored rule **overfits the single fixture** (it pins
`valueNum: 18500` instead of comparing the invoice against the jurisdiction
limit), and the engine accepted it because the expectation has only one
observation. Acceptance must therefore require generalization — several
fixtures spanning different values, plus the held-out calibration split —
before a pack is frozen. The sensing cache is also model-agnostic (its key is
`backend|text|prompt`), so the model switch needs a deliberate cache bust
rather than silent reuse.

**Blind cold-start bench, Rust end to end (2026-12-09).** Target: a fresh
clone of express (43fca52), no `.facty/` directory anywhere. Ontology induced
from the tree (`{lib/**,index.js}` / `test/**`, zero model calls); sensing
live in Rust (ureq) at `deepseek-v4-1-flash-1017`, max thinking; the naive
adversary is the same harness's `one_shot` arm on the same model. Same 30
cases, same labels:

| Arm (Rust) | Correct | False blocks | Over-block | Reason exact | Tokens | Avg ms |
|---|---|---|---|---|---|---|
| **F_rs blind** (induced ontology, 34 narrow calls) | **29/30** | **1** | **0.091** | **10/10** | narrow calls; replay 0 | 5,227* |
| A_one_shot (naive judge, 1 turn) | 15/30 | 15 | 0.600 | 2/10 | 151,779 | 20,398 |
| B_agent (up to 8 turns, settles naturally) | 16/30 | 14 | 0.583 | 2/10 | 291,206 | 38,072 |

The fair-turn arm gets the gate's per-case budget (up to eight review passes,
stopping when the answer settles). It settled in 2–3 turns on all 30 cases
and did not improve: turn parity does not rescue a harness-less judge, it
only multiplies its cost.

**Evidence ladder (2026-12-09).** Before a sensed claim can block, it must
now (1) quote the sentence of the description the diff supposedly
contradicts — no quote, no block — and (2) survive a second, independent
corroboration call that puts the quote back against the diff. The blind run
records it: 29/30, one false block, 10/10 reasons, **1.17 calls per case
(max 2)**. The remaining false block is instructive: the model quoted a body
sentence *and* corroborated the contradiction on that call — a confident
wrong read, not an uncheckable one. Evidence requirements shrink the
unverifiable class; they cannot make a sensor right. That residual class is
the human-review lane: `blocked` and `unproven` route to a person with the
trace, the override commits as a `Turn`, and calibrate over the repo's merged
history decides whether R4-only blocks should demote to `unproven`.

**Second target repo, blind (2026-12-09): nestjs/nest.** A fresh clone
(41d2d06) with no ontology file; induction now handles any layout — a
path-aware glob matcher (`**` across segments, `*`/`?` inside one) plus
filename-shape inference gives `packages/**` and
`{integration,packages}/**/*.ts`, with the TS/jest assertion vocabulary.
The harness default is now blind + live: `--repo-dir` induces at run time,
uncached claims are fetched unless `--replay`. Same 68 scored cases:

| Arm (Rust, deepseek max) | Correct | False blocks | Over-block | Catch | Reason exact | Tokens | Avg ms |
|---|---|---|---|---|---|---|---|
| **F_rs blind** (induced) | **57/68 (0.838)** | **1** | **0.067** | 14/24 | 12/14 | narrow; replay 0 | 19* |
| A_one_shot | 30/67 (0.448) | 37 | 0.607 | 24/24 | 0/24 | 490,602 | 28,916 |

The gate wins accuracy, false blocks, reason naming and cost again. It loses
one axis here: **catch rate** — all ten misses are the `M3` smuggled-source
family, the gate's known sensing-leniency gap from the earlier bake-off. The
naive judge catches them only by blocking 37 of 43 good changesets.

**The targeted coverage question was tried and does not work (2026-12-09).**
The first answer to `M3` was to ask, per uncovered behavioral file, "does the
description say this file's change is part of the PR?", and to require a quote
when the answer is yes. Measured on the same nest corpus: catch rate unchanged
at 14/24 (the model answered `described: true` on the smuggled files), sensing
calls per case rose from 1.22 to 1.79, and a new false block appeared
(ne-17667). The change is reverted; the runs are kept as
`runs/rs-blind-nest-v2.jsonl` and `runs/rs-blind-express-v2.jsonl`.

**The rule that works is structural, not descriptive (2026-12-10).** The smuggled
file is a code file the repository's own tree cannot place: `src/ajax.js` in a
monorepo whose code lives under `packages/**`. Every changed path should fall in
a known tree — source, tests, config, or one of the repo's own side trees
(samples, tools, fixtures). A code file in none of them is a change the
repository does not explain, and it needs no model call to see.

Shipping that rule needed one repair underneath it. Induction named the test
tree with the longest common filename suffix, so nest's tests became
`{integration,packages}/**/*.ts` — a pattern that also matches every library
source file, which quietly disabled any source/test distinction. Test patterns
are now anchored on the test naming shape (`**/*.spec.ts`, `**/*_test.py`) and
on test directories (`tests/**`, `crates/**/tests/**`), carried as
`TestTree.extra_patterns`, and the induced ontology records side trees in
`Ontology.other`. The gate's new check is `unexplained-file`; a description that
names the file withdraws it, so a PR that introduces a new tree still passes.

Measured with `facty-rs calibrate` over labelled corpora, no sensing: nest
catches all 12 `M3` cases with 0 flags on 30 clean and 15 exempt cases; express
flags nothing. Full blind runs, same arms as before:

| Arm (Rust, deepseek max) | Correct | False blocks | Over-block | Catch | Reason exact | Calls/case |
|---|---|---|---|---|---|---|
| **F_rs blind v5** (nest) | **68/69 (0.986)** | **1** | **0.040** | **24/24** | 23/24 | 1.62 |
| **F_rs blind v5** (express) | **29/30 (0.967)** | **1** | **0.091** | **10/10** | 10/10 | — |

The gate now wins every axis against the naive judge on both corpora, including
the one it used to lose. The remaining false block is unchanged and not
mechanical: ne-17667 is a sensed `R4` claim that the description contradicts
the diff, and the model read it wrong.

The dense check — source changed, no changed test, and the file unnamed in the
description — was calibrated too and ships as a *candidate* measurement only
(`facty-rs calibrate`), not as a blocking rule: on nest its short-circuit on any
changed test file leaves it able to fire only on single-file PRs. The structural
check subsumes it on this evidence.

*one case hit the reasoning budget and needed a 64k retry (155 s); the rest
replay from cache in tens of milliseconds.

Two honest notes. The single false block is a *sensed* R4 on a merged PR
(description claimed contradictory), not a mechanical error — the gate can
still be wrong when the model reads wrong, which is why claims are cached and
the verdict is replayable rather than trusted. And sensing varies across
calls: ex-2237 flipped from blocked (first attempt, 4k budget) to ready after
the 64k retry on the same prompt — temperature 0 does not make a reasoning
model byte-stable, so the cache is what makes a verdict reproducible.

**Discovery rungs landed (2026-12-09).** The base layer is committed — the
artifact shapes, the generic gate rules (R9, the config exemption, R1, R4,
R5), the glob semantics — and the project layer is discovered.
`facty-rs ontology observe` emits the structured scan a sensing loop reads:
languages, top-level roots with code/test counts, detected test frameworks,
build markers, and the files that carry the repo's own written conventions.
`facty-rs ontology drift` compares a committed ontology with the current
tree. The demo is the argument for continuous discovery: the hand-authored
facty ontology already misses **39 Rust files and 4 Rust tests**, with `rust`
and `web` as new source roots — the repo outgrew its ontology during this
very session. Re-induced from the tree, drift is empty. Induction also grew
multi-root test patterns (`{rust,tests}/**`) and case-insensitive convention
matching, both caught by the drift report itself.

## The harness loop: compiler errors as the corrective channel

The direction once the stack is up: lean on the engine and the compiler to
run more iteration loops, because every failure is already a typed,
machine-readable message the harness can hand back to the model. Two loops,
one property — the error channel is deterministic:

1. **The code loop.** Coding agents get `cargo check`, `cargo test`, clippy
   and the selftest as feedback. Rust's diagnostics are per-line, structured
   and fast once the dependency graph is warm, so a failed generation is
   cheap to retry, and the retry budget buys convergence rather than noise.
   The compiler decides whether the loop continues; nothing here is
   LLM-as-judge.
2. **The knowledge loop (pack authoring).** An LLM proposes rules,
   constraints and hypotheses as data; schemars' schema rejects malformed
   documents; the engine replays the bundle's fixtures; failed expectations
   (a hypothesis that should have been pruned, a score outside tolerance, a
   non-deterministic replay) come back as structured diffs. The model edits
   the data, never the engine — the ratchet's inductive step with a
   compiler-grade error channel.

The benchmark rewrite follows from the same shape. The auto-merge benchmark
becomes case bundles plus fixtures plus expected verdicts: every scored
decision carries deterministic provenance (artifact ids, rule ids, the
derivation chain) and a trace on disk that replays without the model.
Competitors relying on LLM-as-judge can quote a score; this benchmark
replays the verdict. The claim to measure, not assert: false-positive
changeset rejections at equal or better catch rate — the axis facty-bench
already reports (191/191, zero false rejections).

## What stays untouched

The signed bundle format and signatures (language-independent JSON +
Ed25519; `bundle sign|verify|load` ports, the artifacts do not). The React
SPA and the ops registry contract (ADR-0020, ADR-0022). The Postgres
orchestration schema (ADR-0021) — the orchestration tier is above the engine.
SmolVM isolation, the egress allow-list, the Vibe profiles, the skills, the
SDLC scripts, the pack-factory loop. ADR-0013's run spectrum and ADR-0003's
invariants move with the code, unchanged.

## Open questions for the PO

1. **Sensing crate:** genai (thin, `mistral::` verified, structured output,
   OTel) as the pydantic-ai analogue — agreed? rig stays the fallback if the
   exploratory profile ever wants tool loops.
2. **Query surface for LLM reads:** which dialect replaces Cypher over the
   gateway — a typed JSON query dialect, or Datalog-shaped? The affordance
   experiment reruns on the winner.
3. **Fernet exports:** one-time re-encryption to age/AES-GCM at migration,
   or a compat-read path? (Ed25519 bundle signatures are unaffected either
   way.)
4. **`.msg` evidence:** accept a small parser sidecar for rare formats, or
   drop the format from the port's first cut? What does the real evidence
   mix in our bundles actually contain?
5. **Scryer angle:** does the ADR-0012 Prolog dialect revive in-process
   (scryer-prolog in Rust) now that the TerminusDB image (and its `swipl`)
   is gone — or does it stay retired until a pack needs it?

## Sources

Primary, live-verified 2026-12-09: crates.io API (every version, date, and
download count in the table), GitHub API (stars, push dates, languages:
openai/codex, astral-sh/uv, astral-sh/ruff, knowsys/nemo, rust-lang/datafrog,
verus-lang/verus, EricLBuehler/mistral.rs, 0xPlaygrounds/rig,
modelcontextprotocol/rust-sdk; for the Go comparison:
modelcontextprotocol/go-sdk, openai/openai-go, anthropics/anthropic-sdk-go,
googleapis/go-genai, tmc/langchaingo, cloudwego/eino, google/mangle,
open-policy-agent/opa, cel-expr/cel-go, hyperjumptech/grule-rule-engine,
a-h/templ, starfederation/datastar, danielgtaylor/huma, go-git/go-git,
ichiban/prolog, gzuidhof/tygo), tokio.rs Topcoat announcement (full text),
genai and mistral.rs READMEs (full text, provider namespaces),
modelcontextprotocol/rust-sdk repo.

Secondary, read for community pattern claims: ai.engineer World's Fair 2026
schedule pages; the ai.engineer knowledge library's "Software factories"
topic entry (read in full); daily.dev "5 Trends That Defined AI Engineering
at World's Fair 2026"; WorkOS interview "Zed's Anant Goel on evals, agent
context, and the limits of git" (at the Fair); encore.dev "Best Rust
Framework for Building AI Agents (2026)"; rig.rs and rustify.rs ecosystem
overviews; thenewstack.io on Zed Delta; InfoQ "Another Rust Rewrite: OpenAI's
Codex CLI Goes Native" (2025-06); OSS Insight "The Rust Shift: How GitHub's
AI Agent Infrastructure Changed Languages" (2026); the
neurosymbolic-ai/symbolic-ai-engines comparison; AutoVerus (2409.13082),
KVerus (2605.03822), and "Can LLMs Reason Like Automated Theorem Provers for
Rust Verification?" (2603.18334); slsa.dev v1.2; restate.dev; lib.rs
dagger-sdk; google/or-tools issue #953 (Go bindings not planned);
mitchellh/go-z3 and aclements/go-z3; the 2026 Rust-vs-Go AI-infrastructure
comparisons (dev.to benchmark piece; Saurabh Shukla's guide).
