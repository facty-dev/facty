# Facty — merge AI-written pull requests without reading them

> **The implementation is Go** (one module at the repository root). The Rust
> workspace this README was written against was deleted on 2026-12-16; see
> [docs/PORT-TO-GO.md](docs/PORT-TO-GO.md) for what moved where and what is not
> ported yet.

*put the fact in software factory*

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

**Bottom line.** Facty reviews a pull request and returns one of three verdicts:
`ready`, `blocked` or `unproven`, with the checks behind it. Around that
judgement it runs the rest of the software loop: it holds the intent tree that
says what is being made true, derives the spec for one slice, drives an agent
until the repository's own tests pass, and merges what it can defend. A language
model reads the evidence. The rules decide, and every verdict replays.

One binary, on any repository in any language. No server and no model in the
verdict path; the optional dashboard is the only piece that needs a database.

## The loops

```mermaid
flowchart LR
  I["intent tree"] --> S["slice and spec"]
  S --> R["run: write, test, fix"]
  R --> G{"gate"}
  G -- ready --> M["merge"]
  G -- blocked or unproven --> H["a person"]
  M -- evidence --> I
```

Three loops ride the same spine at three scales: a change, a slice, and the bet
the slice was meant to test. The intent loop is human-paced. The code loop runs
while an agent works. The merge loop runs on every pull request.

### The intent loop

`strategy/tree.json` holds the outcome the project serves, the problems in the
way, the bets against those problems, and the slices that test a bet. A slice
carries a hypothesis and a pass signal: a measure, a threshold, and the
committed artifact the value is read from. The signal is stated so it can fail,
and `facty strategy experiment-evaluate` records what it said. The command
`facty strategy slice EXP-2` prints the lineage behind one slice; the dashboard
draws the same tree. A problem with no evidence attached reads as `unproven` on
every surface, the CLI included.

### The codegen loop

`facty strategy spec EXP-2` derives the spec from the tree and the repository's
ontology: the problem, the bet, the path a person walks, what passes, and what a
change looks like here — where source and tests live, which runner decides, how
an assertion is spelled. `facty run` takes that spec, makes a worktree and a
branch, and hands the brief to `--proposer`, a command that reads standard input
and edits the tree. A harness, a model client and a shell script are all
proposers. The tests decide whether an attempt landed.

### The fixing loop

A failed attempt goes again with its failure in hand: the last forty lines of
test output become part of the next brief. Two bounds stop it, on attempts and
on rounds where the failure output did not change, so a loop that is busy
without getting anywhere ends rather than spends. A green attempt is judged once
more by the gate on the diff a reviewer will see, then committed to the branch.
Pushing and opening the pull request are separate flags, because those are the
steps a person authorises.

### The merge loop

`facty gate-pr` fetches the pull request, reads it into claims, and decides.
`--comment` posts the checklist, `--label` sets `facty:<verdict>`, and `--merge`
merges when the verdict is `ready` and the repository's own checks are green.
Auto-merge is on for an adopted repository; `.facty/auto-merge.json` holding
`{"enabled": false}` turns it off, and a file that cannot be parsed does the
same. A failing or still-running check stops the merge whatever the verdict
says, because the gate is a layer over what the repository already enforces,
not a replacement for it.

## What the gate judges with

A diff means nothing to the gate on its own. It judges against an ontology:
where source and tests live, which runner decides, how an assertion is spelled,
which other trees the repository holds, and the priors and exemptions measured
from its own history.

`facty adopt` induces that document from the tree. Induction is a deterministic
walk over tracked files, with no model call, and calibration then measures the
gate against the repository's merged pull requests, where every block is a
false rejection. After that, `facty ontology drift` reports where the committed
document has fallen behind the tree, and `facty ontology extend` proposes the
claims the repository supports and the document does not make. A person accepts
or refuses each one.

```mermaid
flowchart LR
  C["changeset"] --> G{"gate"}
  O[("ontology")] --> G
  G -- ready --> M["merge"]
  G -- blocked --> W{"whose fault?"}
  W -- the change is fixed --> C
  W -- a person widens the document --> O
```

An ontology edit changes what judges every future change. A loop that could
widen its own document to get through the gate would be grading its own
homework, so a run may propose a claim and never accept one. That is also what
keeps the accumulated document worth trusting: it only grew where somebody
looked.

## How a verdict is reached

Reading is the probabilistic half. A model turns a description, a diff, a
repository's shape, or a first guess at what is going on into typed claims, each
pinned to a cache entry keyed by its prompt.

Judging is code: every claim names the evidence that would falsify it, the
falsified claims are eliminated in one pass, and the survivors become the
verdict. A claim whose falsifier could not be evaluated is `unproven`, never a
pass. That is retroduction, inference to the best explanation, with the
explanation written down.

Because the reading is cached and the judging is deterministic, a decision
replays. `facty explain decision.json` prints the same verdict, the same
reasons and the same trace without a model call. The explanation a person reads
comes from the engine, so the words and the decision cannot disagree.

### The same engine on a domain

The review gate is one consumer of the engine. The other is the detective DSS
the repository started as: signed packs of rules, hypotheses and constraints
under `bundles/`, one per domain — fraud, incidents, contract claims.
`facty cases` lists them and `facty selftest` replays them to their expected
verdicts; loaded into a case store, `facty why` explains one in plain language.

## The results

Two repositories we did not tune for, blind cold start: a fresh clone, no
ontology, the tool induces one from the tree. The adversary is the same model,
the same evidence (title, description, diff), the same harness, and up to eight
review passes. Every arm sees exactly the same inputs.

| Target | Arm | Correct | False blocks | Defects caught | Reason named | Cost per pull request |
|---|---|---|---|---|---|---|
| **expressjs/express**<br>30 pull requests | **Facty** | **29/30 (0.97)** | **1** | **10/10** | **10/10** | 8.4k tokens, 1.5 calls |
| | LLM judge, one pass | 15/30 (0.50) | 15 | 10/10 | 2/10 | 5.1k tokens |
| | LLM judge, up to 8 passes | 16/30 (0.53) | 14 | 10/10 | 2/10 | 9.7k tokens |
| **nestjs/nest**<br>69 pull requests | **Facty** | **68/69 (0.99)** | **1** | **24/24** | **23/24** | ~1.6 calls (tokens not yet measured) |
| | LLM judge, one pass | 30/67 (0.45) | 37 | 24/24 | 0/24 | 7.3k tokens |

A judge that blocks 37 of 43 good changesets catches everything and is useless,
which is why the false-block column sits next to the catch column. Facty's one
false block in each repository is a model misreading that survived
corroboration. That misreading is the argument for pinned claims: the next
person can see what was read, and replay the verdict without paying for it
again.

On cost, plainly: **facty spends more tokens than a one-shot judge on the same
pull request** (8.4k against 5.1k), because every claim is read at maximum
thinking and a block may add a second call to corroborate it. A false block
costs a maintainer an afternoon; a replay costs nothing. Inducing the ontology
is mechanical and free.

On a real repository's own history, where every sample shipped and any block is
therefore wrong: **expressjs/express, 49 merged 2026 pull requests, 49 `ready`,
zero false rejections, 0.35 paid model calls each.**

The harness, corpora and raw run files are public:
[facty-dev/facty-bench](https://github.com/facty-dev/facty-bench). Every number
above reproduces from a committed JSONL file.

## Install and run

```bash
cargo install --git https://github.com/facty-dev/facty facty-cli --locked
```

That builds one binary called `facty` on Linux, macOS and Windows. Prebuilt
Linux binaries are on the
[releases page](https://github.com/facty-dev/facty/releases); on other platforms
use the command above.

```bash
cd /path/to/your/repo
facty adopt . --remote your-org/your-repo   # induce the ontology, calibrate on merged PRs
facty gate-pr your-org/your-repo 123 \
    --ontology .facty/ontology.json --cache .facty/claims --comment
```

The other half of the loop, on a repository that keeps a strategy tree:

```bash
facty strategy tree                       # the outcome, problems, bets, slices
facty strategy spec EXP-2                 # what this slice entails here
facty run EXP-2 --proposer ./scripts/vibe-harness.sh
facty strategy experiment-evaluate EXP-2  # did the pass signal move
```

`adopt` writes a report: what it found, how the gate did on that repository's
merged history, and the exact next commands. Step by step:
[QUICKSTART.md](docs/QUICKSTART.md). Every operation, its CLI path and whether a
model may call it: `facty ops`. An agent reaches the same operations through
`facty mcp`. The dashboard is a workspace app rather than a subcommand, and
needs Postgres:

```bash
cargo xtask serve db && cargo xtask serve migrate && cargo xtask serve run
```

## What it will not do

- Merge a pull request that is not `ready`, or one whose repository has a
  failing or still-running check.
- Call a model at merge time. A claim that is not pinned makes the verdict
  `unproven`, which goes to a person.
- Let a run accept the ontology claim that would unblock it.
- Put an agent loop in the verdict path. The code loop is bounded by the
  repository's tests and by facty's attempt counters; a model never decides
  that it is done.
- Pretend to cover what is not built. `sense`, `ingest`, `turn` and `interview`
  are roadmap slices, not commands; `facty mcp` and the dashboard are built.
  See the [roadmap](docs/discovery/roadmap-mvp-rust.md).

## Technical details

<details>
<summary>Repository layout, crates, and the invariants the tests enforce</summary>

- `crates/facty-model` — the artifact types (Fact, Rule, Hypothesis,
  Constraint, Question, Turn, the strategy tree), the schema every write is
  checked against.
- `crates/facty-engine` — forward/backward chaining and constraint pruning.
  Depends only on `facty-model`, `serde`, `serde_json`, `sha1`; a test fails the
  build if it grows a network, clock or random dependency.
- `crates/facty-bundle` — signed packs: Ed25519 over the canonical manifest,
  content hashes, keys in `~/.facty/keys`.
- `crates/facty-gate` — the review gate: mechanical rules, sensing with a pinned
  cache, ontology induction, drift and extension, and the contract a slice has
  to satisfy before the tree will take it.
- `crates/facty-forge` — the GitHub API, including the rule that only a `ready`
  verdict may merge and that the target's own checks decide first.
- `crates/facty-git`, `facty-store`, `facty-author` — target-repo worktrees, the
  strategy tree with its specs and run records, the pack-authoring loop.
- `crates/facty-cli` — the `facty` binary. One ops registry renders both the CLI
  and the MCP tool list, so the two surfaces cannot drift apart.
- `crates/facty-serve` — the dashboard (ADR-0023), a Laravel Rust application
  with its own Postgres database, reading artifacts the engine committed.

Acceptance: `cargo xtask selftest` replays the pinned case packs to their
expected verdicts byte for byte. `cargo xtask e2e-slice` runs a slice from
statement to spec to loop to commit to verdict with no network and no model, and
then shows the gate refusing a hollow test. `cargo xtask test` runs the
workspace suite, including the gate regression corpus and snapshot tests of
every decision. `cargo xtask lint` adds per-function complexity and
self-admitted debt to fmt and clippy.
</details>

## Documentation

| Start here | |
|---|---|
| [QUICKSTART.md](docs/QUICKSTART.md) | install, adopt, shadow mode, enable and disable merging |
| [docs/ONTOLOGY-LAYERS.md](docs/ONTOLOGY-LAYERS.md) | the layered ontology, and why merge is the spearhead |
| [docs/PHILOSOPHY.md](docs/PHILOSOPHY.md) | why determinism, and where the model belongs |
| [docs/adr/](docs/adr/) | the decisions, with their tradeoffs |
| [docs/STACK.md](docs/STACK.md) | the stack layer by layer: what is invariant, what is this ecosystem's pick |
| [docs/discovery/roadmap-mvp-rust.md](docs/discovery/roadmap-mvp-rust.md) | what is built, what is next |
| [facty-dev/facty-bench](https://github.com/facty-dev/facty-bench) | the benchmark, the corpora, every raw run |

Apache-2.0.
