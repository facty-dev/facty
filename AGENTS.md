# AGENTS.md — Facty

Instructions for AI agents working in this repo. Read the
[README.md](README.md) for the ELI5 pitch and
[ADR-0003](docs/adr/0003-detective-dss-neurosymbolic-core.md) for the
architecture — this file covers how to *operate* in the repo without
breaking it.

> **There is one implementation: the Rust workspace at the repository root.**
> `./facty` execs the newest of `target/release/facty` and `target/debug/facty`.
> `FACTY_BIN` pins an exact binary, and `--version` reports which one answered,
> because an installed `facty` and `./facty` can be different commits. Every
> crate lives under `crates/`, including the dashboard application
> `crates/facty-serve` (ADR-0023). The Python implementation and its tooling
> were deleted on
> 2026-12-10 when the port finished; commands it owned that are not ported yet
> (`sense`, `ingest`, `turn`, `interview`) are roadmap items in
> [docs/discovery/roadmap-mvp-rust.md](docs/discovery/roadmap-mvp-rust.md), not
> commands. `facty mcp` does exist. The way in is
> [docs/QUICKSTART.md](docs/QUICKSTART.md).

## What this repo is

**Facty** (`facty.dev`) — a domain-agnostic abductive decision-support
system (the "detective DSS"). *Evidence in, verdict out.* Evidence in →
ranked hypotheses with confidence → discriminating tests → verdict with a
full reasoning trace. Two halves, never swapping jobs:

The long framing: a **dynamic, generic verifier** ([docs/ONTOLOGY-LAYERS.md](docs/ONTOLOGY-LAYERS.md)) —
the compiler analogy made live. The knowledge base is layered: committed
base layers (the bundle: reasoning capabilities, the artifact model,
domain best practices) plus layers actively sensed from each new input
source by its type (a repo has repo characteristics, a Python project
adds Python ones, and so on). The factory senses the missing layer,
calibrates it, commits it — the ratchet. Merge is the spearhead
decision (the reverse-centaur relief); the OST experiment loop —
assumptions tested by working software, judged at the top of the test
pyramid (API/contract, regression, e2e Playwright) — is the next
decision domain on the same spine.

- **The brain — the symbolic engine** (`crates/facty-engine`): forward + backward
  chaining rules engine with a constraint layer. Plain deterministic
  code. Rules beat vibes; every verdict replays without the LLM.
- **The senses — the LLM** (Mistral Large 4): reads messy evidence into
  facts, proposes hypotheses and discriminating tests. Probabilistic:
  great at reading, not at being right.

Domains are **bundles** (ontology + rules + constraints, signed — ADR-0006) —
fraud, incidents, security findings, contracts. The engine is the same; the
bundle is the costume. (Sherlock was a detective, not a doctor.) One artifact,
three roles: a knowledge pack, a case's starting pack, and a demo example are
the same signed bundle — a case is a git branch loaded from it (ADR-0007, ADR-0019), a demo
is a bundle plus fixture evidence. A future marketplace/plugin registry is
just a namespace over signed bundle manifests.

The repo is the engine + typed demo cases + the pack factory:

- `crates/` — the workspace: `facty-model` (the artifact types), `facty-engine` (the
  deterministic engine), `facty-bundle` (signed packs), `facty-store` (the git-backed
  stores), `facty-git`, `facty-gate` (the review gate and sensing), `facty-author`,
  `facty-forge`, `facty-cli` (the binary) and `facty-serve` (the dashboard, ADR-0023)
- `bundles/` — the signed bundles (manifest + Ed25519 sig + pack docs + fixtures): packs, case packs and demos are the same artifact (ADR-0006); `./facty selftest` replays the case packs. `ontology-facty-dev` is the repository's own ontology as a signed pack, kind `ontology`: a starting pack for a checkout, seeded with `./facty bundle seed bundles/ontology-facty-dev --to .facty/ontology.json`, never replayed
- `scripts/*.sh` — git-native pipeline, asset sync, e2e demo (bash)
- `templates/sdlc/` — pack-factory templates + agent role prompts (`agents/decision.md`, `agents/coding.md`)
- `docs/` — architecture, discovery, PRDs, ADRs (heavily cross-referenced — follow links)
- `.github/workflows/` — CI gating workflows (merge triggers, SDLC)
- `assets/graph.json` — the asset DAG (single source of truth)
- `.agentic/` — audit trail (`audit.jsonl`), agent message queues, machine-local session state

The SDLC machinery is the **pack factory** — and SDLC management is a
future vertical application of the DSS, not its foundation.

## The artifact model (the common protocol)

Every tool and agent speaks these types. Canonical JSON shapes; one schema,
three projections (git JSON files now, JSONB rows later, codegen TS/Datalog):

| Artifact | Canonical shape | Lives in |
|---|---|---|
| Fact | `{id, type, subject, predicate, value, confidence, source, observedAt}` | `cases/<case>/facts.json` (sensed by the LLM) |
| Rule | `{id, version, pack, when:[conds], then:[actions], salience}` | `cases/<case>/pack/rules.json` |
| Hypothesis | `{id, statement, status, prior, claims:[conds], killer, horse_fate, …}` | `cases/<case>/pack/hypotheses.json` |
| Constraint | `{id, type: eliminate\|support, hypothesis, when:[conds], reason}` | `cases/<case>/pack/constraints.json` |
| Question | `{id, text, slot, mandatory, status, raisedBy, discriminates}` | opened by the engine, filled by the senses |
| Derivation | lineage edge `fact ← rule ← facts` | the trace (engine output) |
| Pipeline/Step | signed per-case step config `{id, steps:[{id, op, mode, surface, order, params}]}` on the case branch | the turn dispatcher's plan (ADR-0010 §3) |
| Turn | `{id, case, pipeline, step, op, mode, surface, actor, inputCommit, options?, choice?, outputCommit}` | per-turn audit record — replay = branch + `FACTY_SENSE=cache` |

Schema: `crates/facty-model` (the artifact model — schema = ontology, enforced on
every write), and the relational projection of it in the dashboard
(`crates/facty-serve/database/migrations/`, ADR-0025).

## Critical rules — read before running anything

1. **The engine owns the verdict.** The LLM senses and proposes; the
   symbolic engine verifies, chains, prunes, and decides. Never put an
   LLM call in the verdict path (LLM-Modulo; ADR-0003 §1). Rules take
   precedence over probabilities. The verdict *function* is pure; the *run*
   around it is a configurable spectrum — `frozen` / `assisted` /
   `exploratory` (ADR-0013). No ReAct loop and no LLM-as-judge in the verdict
   path; an exploratory agent loop elsewhere is a supported client of the
   engine (that is what `facty mcp` is for). Whatever the profile, every LLM
   output that can influence a verdict is gated through the ops layer first
   (typed, committed, replayable), and exploratory verdicts are labelled
   non-authoritative.
2. **Isolation is SmolVM — and the image is not in the tree today.** The
   gondolin/pi runtime is retired (ADR-0005), and so is the container: the root
   `Dockerfile`, `compose.yaml` and `entrypoint.sh` were deleted with the Python
   tree (`b4a62dc`). Nothing in this repo currently builds an image, so
   **do not follow the old instruction to `docker build -t facty .`** — it fails.
   What actually isolates an agent run right now is Vibe's own permission model
   on the host (approval policy, `outside_workdir`, per-tool allow/deny) plus
   `scripts/vibe-guard.sh`, which is weaker than a VM and is known to be weaker.
   Rebuilding the image for the Rust binary is roadmap work, not a solved
   problem; when it lands, the invocation is
   `docker save facty | smolvm machine run --net --image - -- bash` (persistent:
   `smolvm machine create --net --name facty` + `start` + `exec --name facty -- <cmd>`),
   no docker-in-docker inside, and the VM egress allow-list stands
   (api.mistral.ai, registry.npmjs.org, api.uprelic.com).
3. **Secrets stay out of anything that is written down.** No log, no echo, no
   file, no commit, no test fixture. Local dev resolves the key once:
   `export MISTRAL_API_KEY="$(jq -r '.["mistral-subscription"].access' ~/.pi/agent/auth.json)"`
   — the subscription token the retired pi extension obtained by browser sign-in,
   read straight from that file. A production `MISTRAL_API_KEY` in the
   environment always wins over it, so nothing has to change between the two.
   When the SmolVM image returns, the guest sees `MISTRAL_API_KEY=<placeholder>`
   and the host substitutes the real value on egress (the open item in ADR-0005);
   until then there is no guest, and the only boundary is the process environment.
3a. **Where the environment comes from.** There is no repo-root `.env` loader and
   nothing reads one; a `.env` at the root is inert. Five sources, in order of
   precedence:
   - the **process environment** — everything `facty` reads: `FACTY_MODEL`,
     `FACTY_PROVIDER_BASE_URL`, `FACTY_SENSE`, `FACTY_SENSE_BACKEND`,
     `FACTY_ROOT`, `FACTY_KEYS_DIR`, `FACTY_PMAT_BIN`, `FACTY_BIN`, and
     `FACTY_SLICE` (set by `facty run`, not by hand);
   - **`~/.vibe/.env`** — `MISTRAL_API_KEY`, loaded by Vibe, not by facty;
   - **`crates/facty-serve/.env`** — the dashboard's own, gitignored, with the
     tracked `.env.example` beside it. That is the Laravel-Rust convention:
     per-application, not per-repository (ADR-0023);
   - **`.vibe/config.toml`'s `[[mcp_servers]] env`** — what the MCP child is given
     explicitly (`FACTY_PMAT_BIN`);
   - **code defaults** — every variable above has one, so unset is a mode and not
     a failure.
   Measured 2026-12-12, and fixed the same day: an MCP child is spawned with
   **twelve** environment variables — no `FACTY_BIN`, no `FACTY_MODEL`, and no
   `MISTRAL_API_KEY`. So the server cannot rely on anything the session exported.
   `facty-gate` reads the model from `.vibe/config.toml`, the binary through the
   wrapper's git-common-dir lookup, and the key from `~/.vibe/.env` (the dotenv
   Vibe itself loads) when the environment has none. Proved by a `tools/call` to
   `facty_ost_propose_slices` with `live: true` and `MISTRAL_API_KEY` unset: real
   proposals came back and were pinned.
4. **Providers are policy, not code — which the code does not yet honour.**
   AGENTS.md rule 11 stands: open weights first, BYO and local in-VM serving
   first-class, US closed models absent from the default allow-list and never
   special-cased. Today `crates/facty-gate/src/sense.rs` posts to one hardcoded
   endpoint (`api.mistral.ai`) with the model from `FACTY_MODEL`, so changing
   provider is a code change and an egress-allow-list change. The shim that would
   make it config is the experiment named in ADR-0026; do not claim provider
   neutrality until it lands.

5. **`.agentic/audit.jsonl` is append-only.** Never hand-edit or truncate it;
   query with `cargo xtask audit trail`. (The pi agent-run writer is retired with the
   gondolin runtime; the pack-factory port writes it — see ADR-0005/T9.)
6. **Decision artifacts are inputs, not outputs.** Never modify
   `docs/prd/`, `docs/discovery/`, `docs/adr/` when acting as the coding
   agent — unless the PO directs a rename or reframe. Coding agents
   report to `.agentic/messages/coding-to-decision/<NNN>-result.md`.
7. **VM egress is an explicit allow-list** (api.mistral.ai,
   registry.npmjs.org). Don't add network features that assume open
   egress — and don't add web-search tooling (ddgr or similar): cases
   handle sensitive data, so nothing leaves the VM except LLM calls.
8. **Read each stack dependency's docs in detail before building on it.**
   Search-result snippets are not documentation. For every dependency a
   component integrates — the substrate today: git (ADR-0019) with the fact
   index cached beside it (ADR-0027), SmolVM, the Mistral chat API
   (`facty-gate/src/sense.rs`), the Vibe CLI, Postgres and `laravel-rust`
   (ADR-0025) — read the official docs end to end for the
   features we use (`llms.txt` / `llms-full.txt` / per-page `page.md`, the
   OpenAPI reference, and the official client source all count), note the
   version, and log what was read plus every fact that touches our code in
   `docs/research/deps-log.md`. Verify API shapes against the client
   source or OpenAPI, not blog posts. When the docs and the running server
   disagree, trust the server's bind-time errors and record the divergence
   in the log.
9. **Claim only what the engine can prove.** README, docs, and UI copy must
   not oversell capabilities — no AGI-style claims ("better than the median
   person" is not a milestone). Every capability claim maps to a replayable
   artifact: a signed bundle + `./facty selftest`, or a committed
   Turn/derivation trace. (Lesson from the 2026 AI-industry reckoning —
   [docs/PHILOSOPHY.md](docs/PHILOSOPHY.md) §7.)
10. **Human readability is the priority for anything a person reads.**
    Verdicts, traces, PR comments, CLI output, reports, UI copy — every
    surface a human might see leads with names that explain themselves.
    Machine codes (R1, R5, R9…) are trace keys for the benchmark's label
    vocabulary; they never appear as the primary name in human-facing
    output. The reason registry (`crates/facty-gate/src/reasons.rs`) is the single
    source: stable slug, plain-language title, remedy. If a new reason is
    added without a registry entry, that is a bug. **The same rule covers
    private vocabulary, and it applies to contributor surfaces too (PO,
    2026-12-03, a hard rule): the audience for every surface — UI copy,
    docs, task files, commit messages, PR text — is product managers and
    senior engineers, not LLMs.** Coinages like "floor", "rung" or
    "planted defect" never carry meaning anywhere; write the standard
    industry term instead (the dashboard; checks; seeded defects /
    mutation testing). Structured IDs (OPP, ASM, ADR, task numbers) are
    trace keys and stay. Prose on those surfaces
    also passes the tropes check before it ships: the `tropes-check` skill
    (`.vibe/skills/tropes-check/`, mirrored at `~/.vibe/skills/` for
    other projects) holds the catalog of AI writing tells from
    tropes.fyi — README, docs, PR comments, and the communicator layer's
    explanations are all checked against it.
11. **Open weights first; model-agnostic by design.** Provider choice is
    config, not code (`FACTY_MODEL` / the provider registry, ADR-0010 §3):
    BYO open-weight and local in-VM serving are first-class; US closed
    models are not a goal (not allow-listed, no code paths for them).
    Commodity dynamics mean we don't sell the model — we sell the
    deterministic verdict and its audit trail.
12. **The symbolic persistence layer is measured, not assumed.** git is the
    system of record (ADR-0019) and the fact index is a cache keyed by a hash of
    the artifacts it read, never a store beside them (ADR-0027). That
    arrangement is the current default, not a religion. The bake-off
    ([docs/research/persistence-bakeoff-2026.md](docs/research/persistence-bakeoff-2026.md))
    holds everything else equal — corpus, gate logic, model, adversary —
    and measures the alternatives as persistence layers: the
    auto-ontology element model, TrustGraph, and LadybugDB as a candidate
    rather than a component. Substrate
    claims are empirical, the same rule the model layer follows.
13. **Symbolic logic wherever it can apply.** Any ordering, selection or
    judgement that is expressible over typed facts and rules goes through
    `facty-engine`; a hand-written chain is an exception, and the code says
    in one sentence why it cannot be a rule. The engine is the deterministic
    half of everything this project claims, so a decision that bypasses it
    is a decision that cannot be replayed or explained.
    - *First application: the interview.* `crates/facty-gate/src/interview.rs`
      holds the questions as a table and compiles them into a pack per ask:
      one fact per slot (`open:<slot>` / `answered:<slot>`) and one rule per
      question, so "which question next" is forward chaining rather than a
      scan. A question that branches on an answer is a condition on that
      answer's fact, not an `if` around the table. The CLI, the dashboard and
      a harness's question tool all read that one answer, so no surface can
      ask for a problem while the outcome's measure is still missing.
    - *What stays outside the engine, and why:* the pack a case carries (a
      rule cannot be evaluated before it is loaded), the vocabulary itself
      (a table is data, and the engine reads data), and the model's reading
      of evidence — sensing is induction, and the engine is where an induced
      fact is judged.
    - *When the engine lacks an expression, extend the engine.* The interview
      needed "this slot is empty", which conditions cannot say (there is no
      negation), so the caller states it as an `open:` fact. That is the
      pattern: state the negative as data rather than reaching for control
      flow.
    - *What the engine still cannot say, and what that costs.* Conditions
      compare one subject, predicate and value; they have no `matches` for a
      glob, no `in` for set membership, and no negation. That is the whole
      reason two judgements stay hand-written, and both say so beside their
      code: `facty_gate::decide` judges claims about *sets of changed paths*,
      and `facty_bundle::trust` is the floor a symbolic chain stands on — a
      rule pack is itself a bundle, so bundle trust cannot be decided by one.
      Adding those operators is engine work, and the way to do it is a test
      that expresses an existing claim as a rule and proves the same verdict.

## Common commands

```bash
# The product is one Rust binary. ./facty execs target/{release,debug}/facty.
./facty --version
./facty adopt <checkout> [--remote owner/repo]   # induce the ontology, calibrate, write the report
./facty gate-pr <owner/repo> <number> --ontology .facty/ontology.json \
    --cache .facty/claims [--live] [--comment] [--label] [--merge] [--repo-dir .]
./facty calibrate-prs <owner/repo> --ontology <file> --cache <dir> [--live] [--limit N]
./facty gate <case-dir> --ontology <file> [--cache <dir>] [--mechanical-only]
./facty explain <decision.json>      # verdict, remedies, checks, trace
./facty cases                        # the signed bundles
./facty selftest                     # acceptance: every signed bundle, replayed
./facty keys init|list               # Ed25519 keys in ~/.facty/keys (never committed)
./facty bundle sign|verify <dir>     # the signed-bundle gate (ADR-0006)
./facty case|store|target|ontology|author ...   # the factory surface
./facty strategy tree [--json] [--repo-dir D]  # the intent tree: outcome, problems, solutions, slices
./facty strategy goal-create|opportunity-create|solution-create|slice-create|evidence-attach
./facty strategy spec <EXP-id> [--ontology .facty/ontology.json]  # the code spec a slice entails
./facty run <EXP-id> --proposer ./scripts/vibe-harness.sh  # work the slice with a Vibe agent
./facty run <EXP-id> --proposer './scripts/vibe-harness.sh' --push --open-pr owner/repo

# `.vibe/skills/facty-slice/` is the procedure that harness loads: how to work a
# slice, what a golden-journey test is, and what "ready for review" means. To
# continue a stopped run by hand, open its worktree directly
# (`vibe --workdir .facty/worktrees/run-EXP-n`) rather than cutting a second one
# of the same branch: git allows one checkout per branch, and the branch is what
# the run commits and pushes. `scripts/vibe-guard.sh` (+ `vibe-guard-hooks.toml`)
# turns that into a `pre_tool` denial rather than an instruction.
# `scripts/vibe-harness.sh` assembles the agent's prompt from the brief. Vibe's
# `/goal` is Unified Harness only and not available in `-p`, so the durable goal
# is the outer loop: the brief states "done", `--max-turns` is a circuit breaker on one attempt,
# and `facty run` calls the harness again with the new failure output. `--print-prompt`
# prints what the agent would be told, without starting one.
./facty senses pmat --repo <dir> [--out f]  # deterministic sensing: complexity + debt facts
./facty senses list                  # which mechanical sensors this binary can reach
./facty mcp                          # MCP server on stdio (tools/list, tools/call)
./facty ops [--json]                 # the operation registry: CLI path + whether a model may call it
./facty hook                         # the harness hook handler (JSON on stdin)
```

`strategy` edits the intent tree at `strategy/tree.json` — the outcome the
project serves, the problems in the way, the solutions, and the slices that test
them ([PRD-008](docs/prd/PRD-008-opportunity-solution-tree.md)). A problem with
no evidence attached reads as `unproven` on every surface, including
`strategy tree`, which is the rule rather than a rendering quirk. The tree is
one committed document because its invariants are between nodes: a solution
names a problem that has to exist. `goal-create` and `opportunity-create` are
marked `mcp: false` in the ops registry — intent enters from a person, and a
model may propose a solution or a slice because the pass signal decides.

`senses` is the mechanical half of sensing, the counterpart to `sense.rs`:
an external analyzer counts, nothing is inferred, every fact carries
`confidence: 1.0` and a `source` naming the tool and version. Facts are
repo-relative and carry no `observedAt`, so two runs over the same tree are
byte-identical. A missing analyzer is an error, never a clean tree, and each
run emits a `sensor-census` fact so a rule can tell "measured and clean" from
"not measured". Set `FACTY_PMAT_BIN` to pin the analyzer.

**One operation is declared once.** `crates/facty-cli/src/ops.rs` holds the
registry: name, summary, parameters, CLI path, and whether a model may call it.
`facty mcp` renders `tools/list` from it and the CLI dispatches through it, so
the two surfaces share one handler per operation instead of one each. `facty
ops [--json]` prints the table, and `cargo test -p facty-cli --test ops_parity`
drives the built binary to prove the tool list matches the registry and that
both surfaces return the same bytes.

The direction is enforced one way: every MCP operation must be reachable on the
CLI, never the reverse. A test demanding symmetry would put merging on the
model's tool list, which is the one capability that must stay off it.

Repository tasks are `cargo xtask <task>`, a binary in `crates/xtask` (the
`.cargo/config.toml` alias makes it work from anywhere in the workspace). It
replaced the Makefile on 2026-12-11; every command below is typed, and
`cargo xtask <task> --help` is the reference.

```bash
cargo xtask build / test / lint   # release build / workspace tests / fmt+clippy+pmat
cargo xtask selftest              # every signed bundle, replayed
cargo xtask e2e                   # the launch path end to end, no network
cargo xtask e2e-slice             # slice -> spec -> loop -> commit -> verdict, no network
cargo xtask info                  # rustc, cargo, facty versions
cargo xtask gate <case> --ontology <file>
cargo xtask adopt <checkout> [--remote owner/repo]

# The dashboard (crates/facty-serve)
cargo xtask serve db / migrate / run / test / stop
cargo xtask serve sync            # project the tree and the review records into Postgres
cargo xtask serve seed            # the demo user, and the ontology from its signed pack

# Assets and the git-native pipeline
cargo xtask asset init / status / sync
cargo xtask asset lineage <key>
cargo xtask audit trail           # one line per recorded agent run
cargo xtask sdlc new <feature>
cargo xtask sdlc branch <ost|prd|bdd|impl> <feature>
cargo xtask sdlc merge <phase> <feature>
cargo xtask sdlc status / list
```

The binary is the only CLI tool. Anything not listed here does not exist: the
Python implementation was deleted when the port finished, so `sense`, `ingest`,
`turn` and `interview` are roadmap items, not commands. `facty mcp` does exist
(`crates/facty-cli/src/mcp.rs`): it serves the registry's model-callable
operations on stdio, generated from the same `ops.rs` table the CLI dispatches.

The **dashboard** is the application crate
[`crates/facty-serve`](crates/facty-serve/README.md) (ADR-0023) — a Laravel Rust
app inside the workspace, not a `facty` subcommand. Start it from its own
directory, because the framework resolves `.env`, `resources/` and `database/`
from the working directory: `cargo xtask serve db`, then `cargo xtask serve
migrate`, then `cargo xtask serve run`. It needs Postgres. Its tests are
`cargo xtask serve test`, outside `cargo test --workspace`.

It has two surfaces and they answer different questions. The server-rendered pages
ask "what is waiting on me"; the **panel at `/admin`** (`src/admin/`, Halogen, the
admin-panel framework for Laravel Rust and Laravel Go) is the same records as
tables. The panel inherits the rule rather than restating it: its rows are the
projection, so a save calls `src/strategy_actions.rs` — the tree operation the
Strategy page and the CLI call — and a refusal is the tree's own sentence. Halogen
writes a model row itself, and 0.3.0 has no hook that could substitute a domain
operation for that write (the Go edition's `CreateRecordFunc` is not in the Rust
edition), so creates and deletes are refused with a reason and the edit routes
through the tree first. A second Halogen-shaped write path is a bug, not a
convenience: `tests/admin.rs` is where the panel's claims live.

**It binds every interface, on purpose.** `SERVER_HOST=0.0.0.0` in
`crates/facty-serve/.env`, which the tracked `.env.example` ships: the dashboard
runs inside a workspace VM and the person reading it is on the host, where
`127.0.0.1` would answer only the guest. The framework reads `SERVER_HOST` and
`SERVER_PORT` from the application's environment, so this is a setting rather than
code. Two consequences are worth keeping in view: `APP_ENV=local` also switches
Laravel's host check off (in production it answers only `APP_URL`'s host), so the
bind is what decides who can reach the tree — and a deployment that faces a
network sets `SERVER_HOST` back to `127.0.0.1` behind a proxy, and does not run
`local`. The seeded account is `test@example.com` / `password`; anybody who can
reach the port can use it.

The binding is necessary and not sufficient: a workspace VM whose network is NAT'd
reaches the host only through the ports the hypervisor forwards, and a dashboard is
not one of them. The way in from the host is then an SSH local forward —
`ssh -N -L 8000:127.0.0.1:8000 ubuntu@<guest>` — which needs nothing from this
repository and works whether or not the host can route to the guest's address.

Phase vocabularies differ by surface: the decision agent uses
`discovery|prd|bdd|review`; branch names use `ost|prd|bdd|impl`
(`sdlc/<phase>/<feature-slug>`). Discovery ↔ ost are the same phase.

## Conventions

### Shipping changes

- **Docs-only changes go straight to main** — commit and push directly,
  no PR, no gate run (PO, 2026-12-02). The gate's sensing calls cost
  real tokens per run; spend them on changesets with behavior.
- **Code changes have two supported paths.** Use the PR gate (`auto-merge`
  label) when its features are implemented and their deterministic evidence is
  useful; the coverage, test, and description-vs-diff checks are the product
  proving itself. Direct changes with human review are also supported,
  especially while a needed capability is still roadmap work. Do not add gate
  ceremony solely to dogfood Facty.

### Per-workspace environments (`orca.yaml`)

A workspace can run on a disposable four-CPU Ubuntu VM with Multipass, reached
over SSH. The recipe is declared here, under `environmentRecipes`, and its
scripts are in `scripts/orca-vm/`. It is declared rather than left to the
`orca-multipass-workspace` plugin because `orca vm recipe doctor` reads only a
project's own `orca.yaml`: a recipe that lives only in a plugin cannot be
checked from inside the checkout it runs. The scripts began as that plugin's
copy at 1.0.0 and this repository has changed them since — the credential
handoff, the `orca` command, the devtool set — so a plugin bump is a diff to
apply, not a file to copy over. Projects with no recipe of their own still get
the plugin's.

- `orca vm recipe doctor multipass-workspace` is the free gate. It boots
  nothing and checks the recipe id, that each of create, suspend, resume and
  destroy resolves to an executable, and that suspend and resume are paired. It
  is clear only with no `fail` and no `warn`, and repo-relative script paths are
  what keeps it warning-free — an inline command is reported as "not a
  repo-relative path".
- `scripts.setup` is `scripts/workspace-setup.sh`, the part that is this
  repository's own. It installs the pinned toolchain when it is missing, fetches
  crates and builds `facty-cli`, so `./facty` answers for the MCP server and the
  hooks in a fresh workspace. It fails loudly on a machine nobody provisioned
  rather than bootstrapping a toolchain there.
- `orca vm env doctor --run-setup --json` runs inside the VM and checks the
  environment itself: cargo, an agent CLI, Git fetch and a dry-run push, the
  setup script, free disk. `--run-setup` runs `scripts.setup` again and fails on
  a nonzero exit; without it the doctor only reports whether setup has run.
- The image installs by the same manifest rules that doctor checks against
  (`Cargo.toml`, `go.mod`, `package.json`, `uv.lock`, `Gemfile`), so a
  workspace's toolchains follow the checkout. It also installs the tools a
  session reaches for whatever the stack is: ripgrep, git-lfs, shellcheck, tmux,
  tree, zstd, htop, less and openssh-client, beside build-essential, jq, unzip
  and xz-utils.
- `orca` is on PATH in the workspace. The shim at `/usr/local/bin/orca` runs the
  CLI and the private Node the Orca app installs under `~/.orca-remote` when it
  connects, and follows the newest bundle after an app update. Before the first
  connection it prints that Orca has not connected yet, which is the state a
  brand-new VM is in.
- `scripts.setup` runs `orca skills install --all` when that CLI resolves, so a
  Vibe session in the workspace has the Orca skills without fetching one first.
  A workspace whose app has not connected yet gets a warning instead, and the
  next setup run installs them.
- The clone inside a VM keeps every branch the bundle carried as a local branch,
  and lands on the branch the remote calls its default. Both halves matter: a
  clone reads the bundle as a remote, so re-pointing origin at GitHub and
  fetching with `--prune` would otherwise delete exactly the branches that were
  never pushed, and Orca cuts each workspace's worktree from this clone's HEAD,
  so the branch it lands on decides what every workspace starts from.
- Git authenticates through `gh`, and `create` gives every new VM this machine's
  credential: `GH_TOKEN`, then `GITHUB_TOKEN`, then `gh auth token`, piped on
  stdin to `gh auth login --with-token` inside the VM. It is never written to
  the checkout, the recipe or a state file; the copy in the VM is `gh`'s own
  config on a disk `destroy` deletes. `create` then runs a dry-run push and
  warns, rather than failing, when it is refused — a workspace without push
  access still builds, tests and commits. Signing in by hand stays the fallback:
  `ssh -i ~/.local/state/orca/multipass/id_ed25519 ubuntu@<ip> 'gh auth login --web'`.
  Vibe is installed and signs itself in through the browser on first use,
  keeping the OIDC tokens in that VM's home; a `MISTRAL_API_KEY` in the session
  works too. The browser login lives and refreshes on the machine, so a new
  workspace signs in once more.
- Both recipes carry the id `multipass-workspace`: this one, and the plugin's,
  for projects that declare none. Orca refuses two *plugins* claiming one id; a
  repository's own recipe against a plugin's of the same id was not tested with
  a workspace creation. Disabling the plugin
  (`orca plugin disable local.orca-multipass-workspace`) is the fallback if the
  picker lists it twice.

### Rust (the only implementation)

- One workspace at the repository root, `crates/`. `facty-model` (artifact types),
  `facty-engine` (the deterministic engine), `facty-bundle` (signed packs,
  Ed25519), `facty-store` (git-backed cases), `facty-git` (target-repo
  worktrees), `facty-gate` (the review gate + sensing), `facty-author` (the
  pack loop), `facty-forge` (the GitHub API) and `facty-cli` (the binary).
  `facty-serve` is the dashboard application (ADR-0023): a workspace member,
  not a default member, because its tests need Postgres.
- Invariants, enforced by tests: (1) the verdict path is deterministic — same
  artifacts → byte-identical verdict, never an LLM call, a clock or a random
  source; `crates/facty-engine/tests/purity.rs` fails the build if the crate
  grows a network, clock or random dependency. (2) Case records are auditable
  text artifacts on disk; the decision document is the audit trail. (3) The
  engine core stays dependency-light: `facty-engine` depends only on
  `facty-model`, `serde`, `serde_json` and `sha1`.
- **Run `cargo xtask lint` as you go, not only before a commit.** It is fmt,
  clippy with warnings as errors, and then the two checks clippy does not make:
  per-function complexity (`pmat analyze complexity`) and self-admitted debt
  (`pmat analyze satd`). `pmat verify` is deliberately not used — it repeats fmt,
  clippy and the tests. The complexity ceiling is a ratchet at today's worst
  functions (`MAX_CYCLOMATIC`/`MAX_COGNITIVE` in `crates/xtask/src/main.rs`);
  lower it as they get simpler, never raise it quietly. A missing `pmat` is an
  error, not a clean tree, the same rule the sensors follow.
  `pmat analyze vacuous-tests` is informational only: it reads
  `#[laravel::test]` bodies for assertion macros and cannot see that
  `assert_ok()` panics inside the framework, so its five hits on
  `crates/facty-serve/tests/` are false positives. Do not weaken a test to
  satisfy it.
- Sensing lives in `facty-gate` (`src/sense.rs`): typed prompts, a disk cache
  keyed by `sha256("<backend>|text|<prompt>")`, an 8k→64k budget ladder in two
  rounds, `reasoning_effort: max`. `--live` fetches misses; without it a miss
  is `unproven`, never a guess.
- The binary is `facty` (`crates/facty-cli`). `./facty` execs the release build,
  falling back to debug, and says how to build if neither exists.
- Secrets: `MISTRAL_API_KEY` and `GITHUB_TOKEN` (or `GH_TOKEN`) come from the
  environment, never from the repo. Keys live in `~/.facty/keys`
  (`FACTY_KEYS_DIR` overrides) as PKCS#8 v1 PEM plus a base64 raw public key.
- **A judgement is claims, falsifiers and survivors** (ADR-0024). A function
  that returns a verdict names its claims as data, says what evidence would
  falsify each, eliminates the falsified ones in one pass, and reports the
  survivors. A claim whose falsifier was never evaluated is `unproven`, not a
  pass. Mechanical facts are materialised first (`facty-gate/src/facts.rs`) so a
  falsifier has something to match. Applied in `facty-gate::decide` and
  `facty-bundle::trust`; deliberately not applied to guard clauses, which answer
  different questions rather than falsifying one claim. The word is `falsifier`,
  not "killer" — evidence, not outcome.
- **An exemption explains; it does not decide.** The ontology carries
  `exemptions` (`{claim, scope.paths, source}`) and `priors`
  (`{claim, rate, sample, source}`); an exemption whose scope covers *every*
  changed path appears in `Decision.explanations` and in the trace, with the pull
  request that shows it, and never in `reasons`. The verdict is still the rules'.
  `facty ontology scope --ontology … --exemption N [--live]` proposes the globs a
  prose condition covers, through the same client as every other model call and
  writing nothing: a scope becomes an exemption through a person's edit, which is
  what keeps a model from inventing a bypass. An unscoped condition explains
  nothing, which is the state the eight Python-era documents in
  `.facty/ontologies/` are in — their priors and exemptions are readable now
  (aliases on `convention`/`observed_rate`/`sample_size`), and nothing acts on
  them yet.
- **The ontology states what it knows and nothing more.** A field that is absent
  is a field nobody stated: `SourceTree`, `TestTree` and `ConfigTree` default to
  empty, so a document with no `source` claims no path rather than becoming a
  JavaScript project in `src/`. `Ontology::problems()` is the one place that says
  what a document is missing or contradicts — no source tree, no runner, no
  assertion spelling, a rate outside 0..1 or without a sample, a test command that
  does not run the named runner, an exemption scoped to a "pattern" with a space in
  it, the same exemption stated twice — and `knows_the_shape()` is the three
  fields a judgement needs. `version` is the document's shape version, which is a
  different thing from the pack version a bundle manifest carries.
- **The dashboard shows the ontology it judges with.** `/ontology` renders the
  seeded pack through `facty_gate::Ontology` — shape, runner, priors, exemptions,
  and `problems()` — so the page cannot disagree with the gate about what a
  convention means, and `/api/ontology` answers the same document. A checkout with
  no pack seeds no row and the page names the pack it looked for.
- `facty-gate` is split by the question each module answers: `diff.rs` (does the
  changeset parse), `ontology.rs` (what shape is this repository), `facts.rs`
  (what does the patch say, counted), `sense.rs` (what does the model read),
  `pmat.rs` (what did the analyzer count), `observe.rs` (how does the tree
  drift), `reasons.rs` (what a person reads). `lib.rs` holds the claims and the
  verdict, and is for wiring otherwise. New code goes in the module that answers
  its question.
- Dependency policy: current major, maintained (no unmaintained advisories),
  popular enough to have a future. Every decision is logged in
  [docs/research/deps-log.md](docs/research/deps-log.md) with what was read.

### Skills for the dashboard (`.agents/skills/`)

The Laravel Rust agent skills are installed in `.agents/skills/`, the location
the framework's own skeleton uses. Vibe's discovery order includes
`.agents/skills/` for project scope, so there is no `.vibe/skills/` duplicate.
They are the conventions the dashboard crate follows
([ADR-0023](docs/adr/0023-web-stack-laravel-rust-templates.md)); they were
installed ahead of the crate so the conventions exist before the first line of
it is written.

| Skill | Load it when |
|---|---|
| `writing-laravel-rust-apps` | adding any backend feature, route or handler |
| `database-and-models` | models, migrations, typed queries, the ADR-0021 schema |
| `validation-and-input` | ops inputs, query structs, rule sets |
| `auth-and-authorization` | the deferred team tier, whenever it lands |
| `queues-and-workflows` | durable runs, the run state machine, waiting on a human |
| `testing-laravel-rust-apps` | feature tests, factories, fakes, the parity tests |
| `upgrading-laravel-rust` | bumping `laravel-rust` (pair it with the crate's `docs/upgrade.md`) |

`inertia-frontend` is deliberately **not** installed. ADR-0023 renders
server-side views rather than Inertia pages, and an installed skill is an
instruction to an agent: leaving it in place would teach the next session to
build React pages. Add it only if the SPA escape hatch is actually taken.

These are third-party files, copied verbatim from `laravel/rust` branch `0.x`
(2026-12-11). Do not edit them locally; re-fetch on a bump so they stay matched
to the crate version.

### Bash scripts (match `scripts/e2e.sh`)

- `set -euo pipefail`
- Header comment block: purpose, usage, env vars
- Colored helpers: `info/ok/warn/err` (`BLUE/GREEN/YELLOW/RED`, `NC` reset)
- Derive paths via `SCRIPT_DIR`/`PROJECT_DIR` — never hardcode relative paths
- Usage errors print usage and `exit 1`

### Case & pack artifacts

| Artifact | Path | Numbering |
|---|---|---|
| Bundle (pack = case pack = demo) | `bundles/<bundle>/` (manifest + Ed25519 sig + bundle.json) | — |
| Bundle evidence (raw) | `bundles/<bundle>/evidence/` | — |
| Bundle fact fixtures + expected outcome | `bundles/<bundle>/fixtures/` (`facts*.json`, `expected.md`) | — |
| Discovery assets | `docs/discovery/{problems,solutions,assumptions,ost,verticals}.md` | — |
| PRDs | `docs/prd/PRD-NNN-<slug>.md` | 3-digit (`PRD-001`) |
| ADRs | `docs/adr/NNNN-<slug>.md` | **4-digit** (`0001-`) |
| Agent tasks | `.agentic/messages/decision-to-coding/<NNN>-task.md` | 3-digit, next free |
| Agent results | `.agentic/messages/coding-to-decision/<NNN>-result.md` | 3-digit, next free |

Case directories carry the investigation type as a prefix
(`attribution-`, `adjudication-`, `causation-`, …) —
[docs/INVESTIGATION-TYPES.md](docs/INVESTIGATION-TYPES.md).

- Sensed facts carry `confidence` + `source` spans; the engine never
  re-scores them. The pack (rules, constraints, hypotheses) is authored
  with the pack factory; hypotheses are proposed by the LLM sensing half
  (recorded in `SENSING.md`).
- `assets/graph.json` is **derived** from merged branches by
  `scripts/asset-sync.sh` — don't hand-maintain node lineage.

### Docs

ELI5 front and centre; the data flow is expressible in ≤3 mermaid
diagrams, ≤6 boxes each. ASCII diagrams + tables are the house style.
Cross-link liberally; ADRs record any significant tradeoff (template:
`templates/sdlc/adr.md`). A decision that stops holding is **not rewritten**: add
a dated `## Update` block, change the `Status` line to `superseded by ADR-NNNN`,
and bump the header date. The policy, the sources it follows and the planned
thematic consolidation are in [docs/adr/README.md](docs/adr/README.md).

### Agent runtime facts (the Rust tree)

- **Two ways the model is reached, and they never share a code path.** Machine
  sensing and proposing go through `crates/facty-gate/src/sense.rs`: one `ureq`
  client, `POST https://api.mistral.ai/v1/chat/completions`, `temperature 0`,
  `reasoning_effort: max`, a token budget that climbs 8k → 16k → 32k → 64k over
  two rounds, and every answer cached under `sha256("<backend>|text|<prompt>")`
  so a replay costs nothing. The knobs are `FACTY_MODEL` (explicit override),
  `FACTY_PROVIDER_BASE_URL` (default `https://api.mistral.ai/v1`),
  `FACTY_SENSE=live` to fetch a miss, and `FACTY_SENSE_BACKEND` (default
  `pydantic` — it namespaces the existing cache keys, and nothing Python runs).
  Without `FACTY_MODEL`, the model is the one the session is pinned to:
  `active_model` from the repository's `.vibe/config.toml`, read from the file
  because an MCP child does not inherit the session's environment. Coherence is
  the point — a proposal and the agent reading it are the same model unless
  somebody says otherwise. A miss without `--live` is `unproven`, never a guess.
- **Proposing is the same client.** `facty-gate::propose` puts a task, a shape and
  the evidence into one prompt, reads the reply through the same cache, and hands
  it to the engine to accept or refuse (`facty strategy propose-slices`,
  ADR-0026). The engine is the judge; the model only offers.
- **One client, and its four rules.** Every surface — `facty gate`, the CLI's
  `propose-slices`, an MCP tool, a dashboard job — arrives at
  `facty-gate/src/sense.rs`, and none of them owns a second way to reach a model.
  (1) The cache key is `backend|provider|model|text|prompt`: naming the model is
  what keeps a replay honest, and a cache written under the older key is still
  read so the corpora stay pinned. (2) Every call that reaches a provider appends
  a line to `llm-calls.jsonl` beside the cache; a replay writes nothing.
  (3) A proposal that misses a key is asked again **once** with the validator's
  reason, then refused — a second question, cached under its own prompt, never a
  loop. (4) An operation that can spend says so (`Op::spends`, printed by
  `facty ops`), and the MCP server allows 32 such calls per session
  (`FACTY_MAX_MODEL_CALLS`). Adding a model call anywhere else is a bug, not a
  choice — the whole point is that a replay, a verdict and a person's page cannot
  disagree about what the model said.
- **The dashboard asks, and does not decide.** Its Strategy page queues a job
  (`crates/facty-serve/src/jobs/`) that calls the same client on a blocking
  thread and keeps the answer as a draft in `.facty/proposals/<SOL>.json`; the
  question and the judge live in `facty_gate::slices`, which the CLI also calls.
  No request handler calls a model: a page that blocks on a provider times out on
  the day it matters. Accepting a slice stays the form a person presses.
- **The harness calls facty's own tools, and so does a person.** The project
  config registers `./facty mcp` as a stdio server (twelve model-callable
  operations, including `ost_slice`, which answers why a slice exists), and
  `./facty` finds this checkout's build through the git common dir, so the server
  starts inside a worktree too — the case that matters, since `facty run` works
  in one. Nothing depends on an exported variable, which is as well: an MCP child
  is spawned with twelve environment variables and cannot see the session's. One operation spends a bounded model
  call of its own: `facty_ost_propose_slices` proposes slices, the tree refuses
  the ones that break the contract, the answer is pinned by prompt.
  Both surfaces run `auto-approve` — the harness by flag, an interactive session
  by `default_approval_policy` in `.vibe/config.toml` — because a headless run has
  nobody to answer a prompt, and this repo would rather the two modes behave
  alike. What makes that defensible is elsewhere: the hooks below, the guard
  script when it is wired, and the gate on the diff. It does **not** make a
  session sandboxed.
- **Hooks keep a long run grounded, every turn.** `.vibe/hooks.toml` wires four:
  `pre_tool` denies an edit that orphans a closer (R9), `post_agent` runs the
  mechanical gate over the turn's cumulative diff and, inside a run, measures
  the Rust it touched with `pmat` and leaves the count in
  `.facty/tmp/quality.json`, `pre_agent` repeats the slice and that measurement
  before each model call, and `session_start` injects the stack, the measured
  conventions and the tool list. All four fire in an interactive session too
  (this repo is a trusted folder), and the slice comes from `FACTY_SLICE` when a
  run sets it and otherwise from a `facty/EXP-n` branch. The measurement is
  advisory and never denies:
  a function already over the ceiling stays over it, and a retry loop cannot fix
  code it did not write. The gate is the part that refuses.
- **A session opens with the stack, not just the task.** `facty run` builds the
  brief from the slice's lineage — outcome, problems, solution, stage — and exports
  `FACTY_SLICE`, so the `session_start` hook (`.vibe/hooks.toml` →
  `./facty hook`) adds the same chain plus this repository's measured
  conventions and the deterministic tools the session may call. One slice is the
  goal; everything above it stays top of mind without the agent reading a tree a
  worktree may not hold.
- **A child has a deadline, because a hang is not a failure.** `process::run_bounded`
  spawns each attempt in its own process group, drains both pipes, and kills the
  group at `FACTY_RUN_TIMEOUT` (45 min) or `FACTY_TEST_TIMEOUT` (20 min). A timeout
  ends the attempt loop instead of being retried as a test failure — retrying a
  hang is how a run spends an hour learning nothing. Adopted `process-wrap` 11.1.0
  after a spike; the prototype that proved the grandchild dies is a test.
- **Agent work is a harness, not a library call.** `facty run` loops
  `scripts/vibe-harness.sh`, which invokes the Vibe CLI (`vibe -p --trust
  --approval-policy … --max-turns …`) in the slice's worktree. The model comes
  from `VIBE_ACTIVE_MODEL`, set from `active_model` in `.vibe/config.toml`
  (currently `deepseek-v4-1-flash-1017`; there is no `--active-model` flag).
  `scripts/vibe-guard.sh` denies `gh pr merge`, `git reset --hard`, `worktree add`
  and `rm -rf` through a `pre_tool` hook. Pushing the run's branch, committing and
  opening a pull request are allowed: that is the loop's work, and a run that
  cannot push cannot watch its own CI. Merging stays a person's decision (or the
  auto-merge policy's). The harness is not load-bearing: `--proposer` takes any
  command that reads the brief on stdin and works in the worktree, so supporting
  another one later is a script plus a hook adapter rather than a rewrite. None
  is supported today, and that choice is deferred rather than made.
- **A run's self-check senses.** `facty run` judges each attempt twice: the
  repository's own tests decide, and then the gate does. That second check senses
  when it can — the claims a reviewer will read, read while the work is still in
  the loop — and `facty_gate::decide` turns them into the verdict. The model never
  decides: a claim it could not read is `unproven`, never a pass, and the run's
  feedback names how many claims were read and that they are pinned for replay.
  No key means the mechanical layer judges alone, which is a weaker verdict and
  says so. `FACTY_SENSE=cache` (or `replay`, `off`) turns sensing off; `cargo
  xtask test` and `scripts/e2e-slice.sh` set it, so neither the suite nor the
  proof ever reaches a provider.
- **`.vibe/config.toml` is shared on purpose.** The CLI, the harness and a person
  at a terminal read the same file, so keep it to runtime-safe settings (models,
  providers, agent profiles; secrets stay in `~/.vibe/.env`). Several `[[models]]`
  rows are kept: the project `active_model` is `deepseek-v4-1-flash-1017`
  (open-weight, Mistral-hosted, 1M window, max thinking, the PO's directive of
  2026-12-09), and `mistral-large-4-0` stays because agent profiles pin it.
- Pack-factory agent runs (decision and coding roles) run Vibe in SmolVM — T9 in
  `docs/CLEANROOM-METHOD.md`.
- Audit entry shape (appended per run, success or failure):
  `{timestamp, type:"agent-run", role, phase, task, model, thinking, runtime, exit_code, duration_s}`.

### Agent orchestration patterns (current loop and roadmap)

`facty run` currently implements a sequential Manage -> Execute -> Audit loop.
Multi-worker orchestration is not implemented, and the two-agent pattern in
`docs/AGENTIC-RUNTIME.md` is retired design intent. Keep that distinction in
every capability claim (rule 9). Direct changes with human review remain a
supported development mode under Shipping changes; the patterns below govern
Facty's runtime and dogfooding runs, not every contribution.

| Role | Facty boundary today |
|---|---|
| Manage | `strategy/tree.json` and the derived spec freeze the goal, lineage and acceptance checks; `facty run` owns attempts and prior failure evidence. |
| Execute | The external `--proposer` works in one slice worktree; each Vibe attempt starts a fresh session. |
| Audit | Repository tests, mechanical facts and `facty_gate::decide` judge the diff; sensing is pinned and the engine decides. |

- **Durable state uses the existing stores.** Strategy, spec and review
  artifacts remain replayable documents. `.facty/runs` holds current local run
  records and pid claims, and `.agentic/audit.jsonl` stays append-only. The next
  attempt receives prior test and gate evidence, not a compacted transcript.
  ADR-0021 assigns future high-churn supervisory state (runs, agents, sessions,
  activity) to Postgres and replay artifacts to git; never double-track them.
  Derived indexes and entailments are caches, not authoritative state (ADR-0027).
- **Completion requires evidence.** Authoritative readiness requires the
  repository's tests and clean gate evidence; a sensed `unproven` is not ready.
  Offline mechanical-only acceptance is a weaker verdict and must be labelled
  as such. A future reviewer agent can sense or propose typed evidence through
  the ops layer, but the engine decides and the executor never marks its own
  work complete.
- **New orchestration decisions go through the engine.** Ready, next, blocked,
  done and ask transitions go through typed facts and `facty-engine` wherever
  rule 13 can express them; a hand-written exception needs its inline reason.
  Extend the existing artifact model and `ops.rs` registry rather than creating
  a parallel orchestration format.
- **Parallel execution remains roadmap work.** OPP-4b ("concurrent agents stomp
  each other") has no solution or experiment yet. When implemented, start only
  independent ready slices with disjoint file scopes, separate branches and
  worktrees, initially 2-3 workers. Facty creates the worktrees; workers must
  not bypass the `git worktree add` guard. Integrate serially, retain earlier
  checks as regression obligations, and run integrated tests plus the gate after
  each merge. Read-only subagents are for exploration and review only.
- **Continuation has explicit stop conditions.** Existing attempt, stall and
  process timeouts are the baseline. Feed each retry new test or gate evidence
  and stop when the evidence repeats; a timeout ends the run and is not retried.
  A permitted re-run starts from recorded evidence and must not route around a
  circuit breaker. Silence or unverifiable liveness is not proof of exit. The
  outer-loop rule in Common commands stands: `/goal` is unavailable in
  `vibe -p`. `/loop` and Orca automations require explicit authorization and
  stay bounded to residual-work checks; Orca schedules also get a precheck.
- **Spend has an aggregate ceiling.** The spend ledger and
  `FACTY_MAX_MODEL_CALLS` stay in force. Parallel work also needs run-level
  aggregate token and cost ceilings; a per-session limit multiplies with each
  worker.
- **Authority and isolation remain explicit.** `ost_run`, goal creation and
  opportunity creation stay `mcp: false`; a model may propose typed slices or
  evidence but does not start runs, set intent or merge. New operations are
  declared once in `ops.rs`, reachable from the CLI, and model-callable only when
  safe. Starting Orca workers or separate processes requires explicit user
  authorization. Rules 2, 3 and 7 apply to every worker; auto-approve and a
  worktree are not a sandbox.

## Environment quirks (sandboxed agent sessions on this host)

- **git fails on global config**: the sandbox blocks `~/.gitconfig`. Use
  `GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null git ...`.
  Commit identity comes from the REPO-LOCAL config (`user.name` /
  `user.email` — `chartpath` / `chart@fastmail.com`; both facty repos have
  it set) — commit plainly and let it apply. Only pass
  `-c user.name=... -c user.email=...` in a repo with no local config,
  and then use those same values — never invented ones. Also: this repo
  may not be initialized as a git repo yet — the git-native pipeline
  (`sdlc-branch.sh`, `asset-sync.sh`) requires it; check before promising
  pipeline runs.
- **Network egress** from a sandboxed session is restricted by the
  host's pi sandbox allow-list (the project ships no sandbox config).
  Web search/scraping skills will not work from the sandbox — and the
  VM has no web-search tooling by design (cases handle sensitive data;
  its egress is api.mistral.ai + registry.npmjs.org + api.uprelic.com
  only). Do web research on the host, or skip it for sensitive cases.
- Machine-local state is gitignored: `.agentic/tmp/`, `.cache/`, `target/`.

## Documentation index

| Doc | Contents |
|---|---|
| [README.md](README.md) | ELI5 pitch + tagline |
| [docs/PHILOSOPHY.md](docs/PHILOSOPHY.md) | Determinism as baseline, LLM liability, human role (Air Canada case, reverse centaurs) |
| [docs/ONTOLOGY-LAYERS.md](docs/ONTOLOGY-LAYERS.md) | The layered-ontology thesis: the dynamic, generic verifier; decision domains; the spearhead rationale |
| [docs/discovery/verticals.md](docs/discovery/verticals.md) | Product direction + market reasoning |
| [docs/adr/0003-detective-dss-neurosymbolic-core.md](docs/adr/0003-detective-dss-neurosymbolic-core.md) | The neurosymbolic core (the architecture) |
| [docs/discovery/detective-dss-poc.md](docs/discovery/detective-dss-poc.md) | The PoC plan (case vocabulary) |
| [docs/vision.md](docs/vision.md) | The method's philosophical foundations |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Isolation model (SmolVM; ADR-0005) — gondolin model retired |
| [docs/SDLC.md](docs/SDLC.md) | Phase-by-phase gates, outputs, review roles (pack factory) |
| [docs/AGENTIC-RUNTIME.md](docs/AGENTIC-RUNTIME.md) | Two-agent pattern, message protocol, state machine, CI mapping |
| [docs/ASSET-MODEL.md](docs/ASSET-MODEL.md) | Asset DAG, rules engine, audit/reification stream |
| [docs/GIT-NATIVE-PIPELINE.md](docs/GIT-NATIVE-PIPELINE.md) | Branches = assets, merges = materializations, skip-ahead rules |
| [docs/GITHUB-GATES.md](docs/GITHUB-GATES.md) | Workflow wiring, CODEOWNERS, branch protection |
| [docs/USE-CASES.md](docs/USE-CASES.md) | Multi-tenant client isolation scenarios |
| [docs/INTERVIEWS.md](docs/INTERVIEWS.md) | The interview contract: slots, the engine chain that picks the next question, the feed, the screens, and how a kind is added |
| [docs/INVESTIGATION-TYPES.md](docs/INVESTIGATION-TYPES.md) | The seven judgement-driven investigation families + the case-prefix convention |
| [docs/PROVIDERS.md](docs/PROVIDERS.md) | Custom LLM providers — what the code does today, then the contemplated design (config, auth flow, workbench UI) |
| [docs/adr/](docs/adr/) | Decision records (start at ADR-0001; ADR-0001's gondolin session rules retired by ADR-0005) |
| [ADR-0024](docs/adr/0024-a-judgement-is-claims-and-falsifiers.md) | How a judgement is written: claims, falsifiers, survivors; `unproven` is a verdict |
| [docs/adr/0005-cleanroom-stack-replaces-poc.md](docs/adr/0005-cleanroom-stack-replaces-poc.md) | ADR-0005: the cleanroom stack (SmolVM + Vibe CLI), with an update block recording where the Rust port landed |
| [docs/CLEANROOM-METHOD.md](docs/CLEANROOM-METHOD.md) | methodology → cleanroom mapping + triage of not-yet-native reasoning patterns (T1–T10) |
| [docs/research/stack-survey.md](docs/research/stack-survey.md) | backend survey + cleanroom proposal |
| [docs/research/ui-ux-review-2026-12-12.md](docs/research/ui-ux-review-2026-12-12.md) | the dashboard's screens read against the projects they compete with: what we borrow, what we refuse |
| [docs/research/ontology-extension-2026-12-13.md](docs/research/ontology-extension-2026-12-13.md) | when a block is the document's fault rather than the change's, and why the run may propose an extension but never accept one |
| [docs/research/decision-artifacts-2026-12-13.md](docs/research/decision-artifacts-2026-12-13.md) | what the comment carries, what stays local, and why a judgement belongs on the commit (a git note) rather than in the tree |
| [docs/research/interview-as-slots-2026-12-14.md](docs/research/interview-as-slots-2026-12-14.md) | the interview as slot filling: questions depend on slots, the order is derived, and the engine is for fact patterns |
| [docs/research/pack-evidence-2026-12-13.md](docs/research/pack-evidence-2026-12-13.md) | what "evidence" means for each pack kind, and why a catalogue count needs a question |
| [docs/research/product-strategy-ux-2026-12-12.md](docs/research/product-strategy-ux-2026-12-12.md) | the strategy half: how Aha!, Jira Product Discovery, Productboard, ProdPad, Maze and Dovetail treat an opportunity, and which patterns the tree should borrow |
| [docs/research/deps-log.md](docs/research/deps-log.md) | dependency docs log (rule 8): versions, what was read, live-verified divergences |
| [docs/QUICKSTART.md](docs/QUICKSTART.md) | install, adopt, shadow mode, enabling and disabling merge |
| [docs/discovery/roadmap-mvp-rust.md](docs/discovery/roadmap-mvp-rust.md) | the roadmap to public launch, slice by slice |
| [bundles/](bundles) | the signed bundles — packs, case packs and demos in one form |
