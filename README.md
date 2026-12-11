# Facty — merge AI-written pull requests without reading them

*put the fact in software factory*

[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

**Bottom line.** Facty reviews a pull request and returns one of three
verdicts — `ready`, `blocked`, `unproven` — with a list of what it checked.
A language model reads the evidence; a deterministic rule engine decides. You
get a decision you can audit, replay, and trust enough to merge on.

Works with any repository, any language. One binary. No server, no database, no
model in the verdict path.

## The short version

- **It decides, it does not chat.** Rules over the diff and the description
  produce the verdict. The model's role is to read text into typed claims.
- **It says "unproven" rather than guess.** If a claim is not pinned, or no
  evidence was gathered, the answer is `unproven` and a person looks. It is
  never a confident maybe.
- **Every decision replays.** A verdict is a JSON document on disk: checks,
  reasons, trace. Replaying it costs zero model calls and produces the same
  bytes.
- **Merging is the default, and reversible.** A `ready` verdict merges; a
  committed file turns merging off; a red or running CI in the target repo
  stops it whatever the verdict says.

## Why a pull request gate, and why that is a software factory

A pull request is the smallest unit of software work that can be judged on its
own. Everything a factory promises — that the change matches the requirement,
that it is tested, that nothing else moved — is decidable at that boundary, and
nowhere else.

That makes review and generation the same machinery pointed in two directions. If a system can
decide whether a change is ready, it can also decide whether the requirement
was met, and it can refuse to go on until it is. Facty starts with the review
side because it is where trust is won and lost, and because it is measurable
today: merged history is a free, honest test set.

The upstream direction is the same machinery: the goal (an opportunity solution
tree), the requirement, the design and the code become typed artifacts, and the
verdict moves one layer up each time. We keep those artifacts in the repository,
in git, next to the code they describe.

One deliberate rule about documents: we do not generate mountains of
machine-flavoured prose. Every artifact records **purpose** (why this exists)
and **rationale** (why this way and not another) in language a person reads in
one pass. If a decision cannot be explained that way, it is not ready.

## The results

Two repositories we did not tune for, blind cold start: a fresh clone, no
ontology, the tool induces one from the tree. The adversary is the same model,
the same evidence (title, description, diff), the same harness, and up to eight
review passes. Both arms see exactly the same inputs.

| Target | Arm | Correct | False blocks | Defects caught | Reason named | Cost per pull request |
|---|---|---|---|---|---|---|
| **expressjs/express**<br>30 pull requests | **Facty** | **29/30 (0.97)** | **1** | **10/10** | **10/10** | 8.4k tokens, 1.5 calls |
| | LLM judge, one pass | 15/30 (0.50) | 15 | 10/10 | 2/10 | 5.1k tokens |
| | LLM judge, up to 8 passes | 16/30 (0.53) | 14 | 10/10 | 2/10 | 9.7k tokens |
| **nestjs/nest**<br>69 pull requests | **Facty** | **68/69 (0.99)** | **1** | **24/24** | **23/24** | ~1.6 calls (tokens not yet measured) |
| | LLM judge, one pass | 30/67 (0.45) | 37 | 24/24 | 0/24 | 7.3k tokens |

How to read it. A judge that blocks 37 of 43 good changesets catches everything
and is useless; that is why the false-block column exists next to the catch
column. Facty's one false block in each repository is a model misreading that
survived corroboration — which is why claims are cached and verdicts replay
rather than trusted.

On cost, plainly: **facty spends more tokens than a one-shot judge on the same
pull request** (8.4k against 5.1k), because every claim is reasoned at maximum
thinking and a block may add a second call to corroborate it. That is the trade
we choose: a false block costs a maintainer's afternoon, and a replay costs
nothing. Inducing the ontology is mechanical and free — the model is never
called to learn a repository's shape.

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
Linux binaries are on the [releases page](https://github.com/facty-dev/facty/releases);
on other platforms use the command above.

```bash
cd /path/to/your/repo
facty adopt . --remote your-org/your-repo   # learn the repo, measure on its merged PRs
facty gate-pr your-org/your-repo 123 --ontology .facty/ontology.json --cache .facty/claims --comment
```

`adopt` writes a report: what it found, how the gate did on that repository's
merged history, and the exact next commands. Step by step:
[QUICKSTART.md](docs/QUICKSTART.md).

## What it will not do

- Merge without a `ready` verdict, or while the repository's own checks are
  failing or still running. Auto-merge is on by default; `.facty/auto-merge.json`
  with `{"enabled": false}` turns it off.
- Call a model at merge time. A missing claim makes the verdict `unproven`.
- Decide from its own prose. The verdict is rules over evidence.
- Pretend to cover what is not built: the investigation commands of the wider
  product (`sense`, `ingest`, `turn`, `interview`, `serve`, `mcp`) are roadmap
  slices, not commands. See the
  [roadmap](docs/discovery/roadmap-mvp-rust.md).

## How it decides

Three parts, separated on purpose:

1. **Senses.** The model reads the description and the diff into typed claims;
   each claim is pinned to a cache entry keyed by its prompt.
2. **Rules.** Deterministic code computes the verdict: does the changeset
   parse, do changed tests assert anything, is a source change accounted for,
   does every file belong to a tree the repository has, does the description
   match the diff.
3. **Record.** A decision document with checks, reasons and remedies, and a
   trace. `facty explain decision.json` reads it back.

`blocked` and `unproven` always route to a person. `ready` is the only verdict
that can merge, and only when the repository has opted in.

## Technical details

<details>
<summary>Repository layout, crates, and the invariants the tests enforce</summary>

- `rust/crates/facty-model` — the artifact types (Fact, Rule, Hypothesis,
  Constraint, Question, Turn), the schema every write is checked against.
- `rust/crates/facty-engine` — forward/backward chaining and constraint
  pruning. Depends only on `facty-model`, `serde`, `serde_json`, `sha1`; a test
  fails the build if it grows a network, clock or random dependency.
- `rust/crates/facty-bundle` — signed packs: Ed25519 over the canonical
  manifest, content hashes, keys in `~/.facty/keys`.
- `rust/crates/facty-gate` — the review gate: mechanical rules, sensing with a
  pinned cache, ontology induction, drift.
- `rust/crates/facty-forge` — the GitHub API, including the rule that only a
  `ready` verdict may merge.
- `rust/crates/facty-store`, `facty-git`, `facty-author` — cases on git
  branches, target-repo worktrees, the pack-authoring loop.
- `rust/crates/facty-cli` — the `facty` binary.

Acceptance: `facty selftest` replays seven signed bundles to their expected
verdicts, byte for byte. `cargo test --workspace` runs 95 tests including the
gate regression corpus and snapshot tests of every decision. `scripts/e2e-rust.sh`
runs the launch path with no network. CI runs fmt, clippy with warnings as
errors, the tests, an advisory audit and the acceptance suite.
</details>

## Documentation

| Start here | |
|---|---|
| [QUICKSTART.md](docs/QUICKSTART.md) | install, adopt, shadow mode, enable and disable merging |
| [docs/PHILOSOPHY.md](docs/PHILOSOPHY.md) | why determinism, and where the model belongs |
| [docs/adr/](docs/adr/) | the decisions, with their tradeoffs |
| [docs/discovery/roadmap-mvp-rust.md](docs/discovery/roadmap-mvp-rust.md) | what is built, what is next |
| [facty-dev/facty-bench](https://github.com/facty-dev/facty-bench) | the benchmark, the corpora, every raw run |

Apache-2.0.
