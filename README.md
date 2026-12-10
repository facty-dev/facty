# Facty — the review gate that shows its work

[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

*Evidence in, verdict out.*

Facty reviews pull requests. It reads the description and the diff, decides
`ready`, `blocked` or `unproven` with a rules engine, and shows every check it
ran. A model is allowed to read evidence; it is never allowed to decide.

It will tell you a pull request is unproven rather than guess. It will refuse
to merge anything that is not `ready`. And every verdict it produces can be
replayed from the files on disk, months later, without the model.

It is also the general form of that idea: a detective toolkit for any pile of
messy evidence, not only diffs. The narrow version is what you can use today.

## Run it

One binary. No database, no server, no Python.

```bash
cargo build --release --manifest-path rust/Cargo.toml
rust/target/release/facty adopt /path/to/your/repo --remote your-org/your-repo
```

`adopt` induces the repository's ontology, measures the gate against its own
merged pull requests (every one of those shipped, so every `blocked` on them is
a false rejection), and writes `.facty/adopt-report.md` with the next command.
From there the loop is `gate-pr` on each pull request, comments in shadow mode,
then `.facty/auto-merge.json` when you trust it.

Measured on expressjs/express: 49 merged pull requests, 49 `ready`, zero false
rejections, 0.35 paid model calls each. Step by step:
[docs/QUICKSTART.md](docs/QUICKSTART.md).

## How it decides

Three things are separated on purpose:

- **The senses — an LLM (provider is config; open weights first).** Reads the
  description and the diff into typed claims, each pinned to a cache entry.
  Probabilistic: good at reading, not trustworthy as a judge.
- **The brain — rules over the diff and the claims.** Deterministic code. It
  owns the verdict: parse, tests, coverage, unexplained files, description
  match. Rules always beat vibes.
- **The record — a decision document.** Checks, reasons with remedies, and the
  trace. `facty explain` reads it back; a replay costs no model calls.

A claim that is not pinned is not guessed at. The verdict becomes `unproven`
and a person decides.

## A dynamic, generic verifier

A static compiler verifies code mechanically — same input, same
output. Facty is the same idea made dynamic: an LLM grounded
symbolically compiles verdicts about any kind of project, for decision
making. The knowledge base is layered — committed base layers (the
reasoning capabilities, the artifact model, domain best practices)
plus layers actively sensed from each new input source by its type —
so the verifier works on a repo it has never seen, a schema, a
policy, a contract corpus. The full thesis:
[docs/ONTOLOGY-LAYERS.md](docs/ONTOLOGY-LAYERS.md).

The decisions do not stop at merges. The same verdict spine can judge
an experiment: in the opportunity-solution-tree loop, an assumption is
tested by building working software, and the verdict layer reads its
test suite — API and contract tests, regression tests, e2e Playwright
acceptance — and answers: *does the working software actually test the
assumption?* Planning through experiments, judged mechanically.

Why merge is the spearhead: agent-driven development floods the review
queue, and the human reviewing machine-paced output is the
reverse-centaur trap. Auto-merge removes the friction; the human keeps
the higher-level decision — *why* this is needed and whether it
serves the goals.

## Does it actually work? (measured, not claimed)

[facty-bench](https://github.com/facty-dev/facty-bench) pitted this
architecture against a raw LLM judge — same model both arms — on real
pull requests with ground truth built from merge history and
construction-true mutations (no annotators, no model opinions):

| Reviewer | jQuery | Express | Django | Kubernetes |
|---|---|---|---|---|
| Raw LLM judge — correct | 85% | 53% | 80% | 81% |
| Raw LLM judge — false positive changeset rejections | 21% | 58% | 38% | 41% |
| **Facty — correct** | **100%** | **100%** | **100%** | **100%** |
| **Facty — false positive changeset rejections** | **0** | **0** | **0** | **0** |

Four repositories, three languages (JavaScript, Python, Go), 191
labeled cases — every one correct, zero good changesets rejected. A
false positive changeset rejection is a good change the review wrongly
turned away. The raw LLM judge does it 21-58% of the time — the
uninstall-me number: a review that wrongly rejects more than one in
five good PRs gets ignored. The verdict
path never calls an LLM, so the same committed inputs replay to the
same verdict — that is the product, and the benchmark is the proof.

### How the DSS is implemented (the expert-system architecture)

Facty is a decision support system built as a classical expert system,
where the knowledge base is *induced from the repository itself* rather
than hand-written by a knowledge engineer:

```mermaid
flowchart TB
    subgraph KB["THE KNOWLEDGE BASE (the pack, committed + PR-reviewed)"]
        ONTO["Ontology<br/>source paths, test paths,<br/>assertion tokens, config patterns"]
        RULES["Rules<br/>R9: the diff parses<br/>R1: tests have assertions<br/>R5: description matches<br/>R5: source changes covered"]
        ONTO --- RULES
    end

    subgraph FACTORY["THE FACTORY (induces the knowledge base from the repo)"]
        RES["research: reads the repo<br/>(tree, CONTRIBUTING, history)"]
        CAL["calibrate: measures false positive<br/>changeset rejections on merged PRs"]
        RES --> ONTO
        CAL --> ONTO
    end

    subgraph ENGINE["THE INFERENCE ENGINE (deterministic — no LLM decides)"]
        SENSE["LLM reads the PR<br/>(senses claims only)"]
        INFER["Rules apply claims<br/>against the knowledge base"]
        VERDICT["Verdict: ready / blocked / unproven<br/>(with named rules + full trace)"]
        SENSE --> INFER
        KB --> INFER
        INFER --> VERDICT
    end

    subgraph SURFACES["THE SURFACES (thin clients — they can never disagree)"]
        CLI["CLI<br/>./facty gate"]
        HOOKS["Agent hooks<br/>(the review runs<br/>whether the agent asks)"]
        CI["GitHub Actions<br/>(4 workflows: CI,<br/>advisory, auto-merge,<br/>calibration)"]
        UI["Web UI<br/>(./facty serve)"]
    end

    VERDICT --> CLI
    VERDICT --> HOOKS
    VERDICT --> CI
    VERDICT --> UI
```

The separation is the product:

| Layer | What it does | What it never does |
|---|---|---|
| **The factory** (LLM, probabilistic) | reads the repo, induces the ontology, proposes rules | decides anything |
| **The knowledge base** (committed artifact) | stores the ontology + rules, reviewed like code | drift (every change goes through PR review) |
| **The engine** (deterministic code) | applies rules to evidence, produces the verdict | call an LLM, use a clock, or roll dice |
| **The LLM in the review** (sensing only) | reads the PR and answers narrow, typed questions | aggregate answers, override rules, or decide |
| **The surfaces** (thin clients) | render the verdict + trace for humans | contain any decision logic |

The verdict is deterministic: same committed inputs (evidence + ontology + rules)
produce the byte-identical verdict, replayable without any LLM call.

### The benchmarked use case: should this PR merge?

The measured decision is concrete: **merge, or block with a named
reason.** Getting that decision right mechanically is what makes
**unsupervised merges** possible — at least into UAT environments, the
tier where review volume is relentless, the decisions are hardest, and
scarce human attention is spent on exactly the checks a machine can be
*proven* to make. Humans stay the head where they matter most:
production merges, policy, the exceptional case.

That is also the structural answer to the **reverse centaur** — the
failure mode where a human sits in front of a machine's confident prose
and automation bias turns them into a rubber stamp (the machine
decides, the human serves the illusion of oversight). Here the verdict
is deterministic code with a plain-language trace: a human who checks
the work audits a legible logical chain; a human who steps back has
delegated to something replayable and inspectable, never to vibes.
([docs/PHILOSOPHY.md](docs/PHILOSOPHY.md) §5.)

## Quickstart

No database server needed — the store is git repos on disk plus the embedded Ladybug view
and [uv](https://docs.astral.sh/uv/). Everything below runs on your
machine, and the demos replay without any API key — the verdict path has
no LLM in it.

```bash
make deps                  # install dependencies
./facty selftest           # acceptance: every signed demo case replays to its expected verdict
bash scripts/demo-ui.sh    # headless end-to-end demo of the Web UI flow
./facty serve              # then open http://127.0.0.1:8080
```

## How it runs

One typed schema (the artifact model) enforced on every write — so
the branch/commit history *is* the audit trail. One operation layer
(`ops.py`) that holds all the logic. Three thin surfaces — CLI, web UI,
AI agent — that hold none of it, and therefore can never drift out of
sync with each other:

```mermaid
flowchart TB
    subgraph VM["SmolVM image — the one portable artifact (ADR-0005)"]
      subgraph SURF["Surfaces — thin clients, no op logic"]
        CLI["facty CLI<br/>(headless: CI driver)"]
        UI["Web UI<br/>web/ via facty serve :8080"]
        HARN["LLM harness<br/>Vibe CLI / any MCP client<br/>+ hooks: the gate runs<br/>whether the agent asks"]
      end
      OPS["ops.py — the ONE op layer<br/>case · ingest · sense · run · turn<br/>interview · prove · query · …"]
      TDB[("Git case branch<br/>schema gate · query engine<br/>commits = audit · replay")]
    end
    CLI --> OPS
    UI -->|HTTP/JSON + SSE| OPS
    HARN -.->|MCP stdio — facty mcp + TDB MCP| OPS
    OPS <-->|docs + read-only WOQL| TDB
    B["bundles/ signed v2<br/>manifest + Ed25519"] -->|verify gate| OPS
```

Every step of a run is a committed **turn** — a recorded, replayable
action — with an explicit determinism mode (ADR-0010 §3):

| Turn mode | Who acts | Replay |
|---|---|---|
| `deterministic` | rules engine over committed state — verdict-path turns are **always** this (ADR-0003) | byte-identical from the branch |
| `ranked` | engine produces the ranked options; a human or the LLM picks within them; the pick is recorded in the `Turn` doc | same options + recorded pick |
| `free` | the LLM acts freely, but every fact it produces carries `confidence` + `source` — nothing pretends to be certain | from the disk cache (`FACTY_SENSE=cache`) |

The questionnaire loop (engine asks, you or the LLM answer) runs as a typed
pydantic-graph; the verdict path never calls an LLM, a clock, or randomness, so
same committed state → byte-identical verdict
(`./facty selftest` asserts this). That's not a preference, it's the product:
in *Moffatt v. Air Canada* a chatbot invented a refund policy and the airline
was held liable — here that failure mode is structurally impossible. See
[docs/PHILOSOPHY.md](docs/PHILOSOPHY.md).

### Run profiles

How much the LLM drives is a dial, not a switch — and the verdict
function stays pure at every setting
([ADR-0013](docs/adr/0013-run-spectrum.md)):

| Profile | Pack | Loop | Who decides | Replay |
|---|---|---|---|---|
| `frozen` | signed, frozen for the run | deterministic pipeline | the engine | byte-identical from the branch |
| `assisted` | the LLM proposes, a human signs | pipeline + sensing | the engine | committed artifacts + `FACTY_SENSE=cache` |
| `exploratory` | the LLM may author rules and queries per case | agent loop + `facty mcp` | the engine is the oracle; verdicts are marked non-authoritative | replay-from-record |

The ratchet: exploration finds something → it becomes a rule → the rule
is signed → the case is re-decided under `frozen` → and then it replays,
same inputs, same verdict. Determinism by construction for the decision;
reproducibility by recording for the search.

## The orchestration layer

Four GitHub Actions workflows, each a thin shell around the one engine:

| Workflow | What it does | When |
|---|---|---|
| `ci.yml` | pytest + the gate regression corpus (keyless, deterministic) | every push and PR |
| `review-gate.yml` | the review on each PR — advisory comments with the named rule and trace | every PR |
| `uat-merge.yml` | the review in **blocking** mode + auto-merge when it passes — the unsupervised merge to UAT | PRs labeled `auto-merge` |
| `calibrate.yml` | false positive changeset rejections, measured over the repo's merged PR history | weekly (Mondays 06:00 UTC) |

The flow: a PR opens → CI tests run, the gate comments with its verdict
(a named rule in plain language, the trace, the remedy) → if the PR
carries the `auto-merge` label, the gate runs in blocking mode: it says
**ready** and the tests pass → the PR merges with no human involved;
it says **blocked** → the named reason is already on the PR and the
check fails. Without `MISTRAL_API_KEY` the review returns `unproven` and
the merge does not happen — fail closed.

This is the reverse-centaur-free merge: deterministic code decides, the
human either audits a legible trace or has delegated to something
replayable — never to vibes.

**The first live auto-merge:** on 2026-11-30, facty's own PR #1 (a
timeout change in the sensing fallback) was auto-merged by the
orchestration layer — the gate said ready, the CI tests passed, the
merge happened with no human involved. `mergedBy: github-actions`.

## Demo cases

Each is one **signed bundle**: a folder of rules, constraints, hypotheses
and evidence, cryptographically signed (Ed25519, ADR-0006). One artifact,
three jobs — a knowledge pack for a domain, a case's starting pack, and a
runnable demo. A case is just a branch created from a bundle
(`facty case init <id> --bundle …`).

- **attribution-silver-blaze** — the horse that vanished, and the dog that didn't bark
- **adjudication-phantom-invoice** — a €38,400 invoice to a vendor that doesn't exist
- **causation-three-am-outage** — checkout degrades at 3 a.m.: our deploy, our cert, an attack, or the provider?
- **assembly-unpaid-invoice** — the Web UI demo: an unpaid-invoice demand letter assembled clause by clause

## Everyday commands

```bash
./facty cases                                        # list the signed bundles
./facty case init <id> --bundle bundles/<name>       # new case = new branch
./facty ingest <evidence-dir> --source demo --case <id>   # evidence in, custody tracked
./facty run <case>                                   # deterministic verdict
./facty turn <case> --all                            # run the signed pipeline turn by turn
./facty interview <case>                             # questionnaire loop (pydantic-graph)
./facty query '<woql-json>' --case <id>              # read-only WOQL against the case branch
./facty serve                                        # HTTP gateway + Web UI on :8080
```

## Read more

| You want… | Go to |
|---|---|
| Implementation details & the full roadmap | [docs/IMPLEMENTATION.md](docs/IMPLEMENTATION.md) |
| The neurosymbolic core (why the engine owns the verdict) | [ADR-0003](docs/adr/0003-detective-dss-neurosymbolic-core.md) |
| The cleanroom stack (TerminusDB + SmolVM + Vibe + pydantic-ai) | [ADR-0005](docs/adr/0005-cleanroom-stack-replaces-poc.md) |
| The triadic runtime (harness + Dagster + TerminusDB via MCP, turn modes, parity) | [ADR-0010](docs/adr/0010-triadic-runtime-parity.md) |
| The review gate: measured-perfect on three repos | [ADR-0015](docs/adr/0015-default-review-gate.md) |
| Any-repo transfer: research → calibrate → gate → replay | [ADR-0017](docs/adr/0017-gate-factory-transfer-protocol.md) |
| The fork preview: replay a repo's real PRs on a fork before live gating | [docs/research/fork-replay-2026.md](docs/research/fork-replay-2026.md) |
| The layered-ontology thesis: the dynamic, generic verifier | [docs/ONTOLOGY-LAYERS.md](docs/ONTOLOGY-LAYERS.md) |
| The persistence bake-off: measuring the substrate choice | [docs/research/persistence-bakeoff-2026.md](docs/research/persistence-bakeoff-2026.md) |
| The gate as a harness hook — guarantees, not suggestions | [ADR-0018](docs/adr/0018-harness-invoked-verification.md) |
| Signed bundles & the trust spine | [ADR-0006](docs/adr/0006-bundle-trust-spine.md) |
| Philosophy: determinism, LLM liability, the human role | [docs/PHILOSOPHY.md](docs/PHILOSOPHY.md) |
| The seven investigation types | [docs/INVESTIGATION-TYPES.md](docs/INVESTIGATION-TYPES.md) |
| Multi-tenant isolation scenarios | [docs/USE-CASES.md](docs/USE-CASES.md) |
| Dependency research log (versions, what was read, divergences) | [docs/research/deps-log.md](docs/research/deps-log.md) |

## Notes

- **Security model:** everything runs inside one SmolVM micro-VM. The
  guest only ever sees a placeholder API key; the host swaps in the real
  secret only when a request goes to an allow-listed host (ADR-0005; the
  host-secret path is the open item).
- **The SDLC machinery in this repo is the factory floor, not the
  product** — it exists to author and review the bundles. One day SDLC
  management itself may become a pack: the engine is domain-agnostic.
