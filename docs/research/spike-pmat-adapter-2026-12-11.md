# Spike: PMAT as a sensor for the gate (2026-12-11)

Question: can [`pmat`](https://github.com/paiml/paiml-mcp-agent-toolkit) supply
facts the symbolic layer cannot compute today (function complexity, debt
signals, a census of files it did not read) and improve what the sensing layer
sends to the model, without adding a second verdict authority?

Method: published release binary, no source build. `pmat 3.47.1`,
`aarch64-apple-darwin`, tarball sha256 `ed174461ea1e21676fc6a28c217007bd2dc4dc6ccbad0ebd794a04472978a4fc`
verified against the published `.sha256`. Two targets, both already in the
repo's replay corpus: the FastAPI package the calibration run uses
(`.cache/replay/fastapi/fastapi`, 54 files, 517 functions) and Facty's own
workspace (`rust/`, 24 files). Every file in both targets was parsed.

No dependency was added and nothing was linked into a crate. All calls were
subprocesses run from `/tmp/pmat-spike`.

## What the analyzers return

| Command | Output shape | Time (54 files) |
|---|---|---|
| `analyze complexity -p <dir> --format json` | `summary` (median/p90/max cyclomatic + cognitive, `technical_debt_hours`) and `violations[]` of `{severity, rule, value, threshold, file, line, function}` | 0.05 s |
| `analyze complexity --files <one file> --format json` | same shape, scoped to one file (65 functions) — the incremental path a gate needs | 0.02 s |
| `tdg <dir>` | graded score with a cap rule (`88.4/100 (B)`, capped from A- by one F-grade file) | ~1 s |
| `analyze satd -p <dir> --format json` | typed debt comments with a census: `files_discovered`, `files_analyzed`, `files_not_read{why}`, `census_balances` | ~1 s |
| `analyze vacuous-tests -p <dir>` | counts `#[test]` functions that cannot fail, plus a count of tests skipped for missing fixtures | ~2 s |
| `tdg baseline create` / `compare` | stored baseline, then a regression comparison against it | — |

Output is JSON on stdout, preceded by human-readable log lines, so a caller
slices from the first `{`.

## Measured

| Target | Files | Violations | Files with violations | Error-severity | Files at error |
|---|---|---|---|---|---|
| FastAPI package | 54 | 104 | 15 | 59 | 11 |
| Facty `rust/` | 24 | 34 | 9 | 12 | 4 |

FastAPI TDG: 88.4/100 (B), language detection Python at 95% confidence, one
F-grade file capping the grade. SATD: 15 violations in 6 files, 53 of 54 files
read (one test file skipped by default), `files_unaccounted: 0`.
`vacuous-tests` on Facty: 0 of 96 test functions cannot fail.

Facty's error-severity violations are per function, not per file, and they land
on the gate itself:

| Function | Cyclomatic | Cognitive | Threshold |
|---|---|---|---|
| `decide` | 26 | 53 | 20 / 30 |
| `balance` | 42 | 165 | 20 / 30 |
| `hollow_test` | 23 | 82 | 20 / 30 |
| `main` (CLI) | 40 | 97 | 20 / 30 |

## Finding 1 — the values are real and cheap

The shape maps directly onto the fact model: a subject (`<file>#<function>`), a
predicate (`cyclomatic`), a value, a source span (`file:line`), and confidence
1.0 because a parser produced it. Cost is negligible next to a sensing call.

## Finding 2 — the default thresholds are repo-hostile

Of the last 80 commits on `main`, 35 touch a file that carries an
error-severity violation at HEAD. On FastAPI, 11 of 54 files (20%) are over the
default thresholds. A rule shaped as "a changed file must be free of error
violations" would have blocked 44% of this repository's merged history and one
fifth of FastAPI's surface.

The measurement is approximate: complexity was read at HEAD rather than at each
commit, and the rule is file-scoped. The rate is the finding either way, since
a state-shaped rule on absolute thresholds produces false blocks at this scale,
and false blocks are the axis the gate is measured on.

## Finding 3 — the regression shape is the one that fits

`tdg baseline create` and `tdg baseline compare` exist, and the useful rule is
built on them: a changed function may not exceed its baseline by more than N,
or a file may not gain a new error-severity violation. `decide()` at 26/53 is
already over threshold and touching it is not a regression, so a
state-shaped rule would flag every future change to it.

This is the same discipline `calibrate-prs` applies to rule candidates. A
complexity rule has to earn its place on the false-block corpus before it can
block anything.

## Finding 4 — copy the census, not the score

The SATD and `vacuous-tests` outputs report what they did **not** read, with a
reason per file, and a `census_balances` flag. That is the same distinction the
senses layer makes between "clean" and "unproven": absence of a fact is not
evidence of absence. An adapter that drops this and reports "0 violations" on a
partial walk would hand the engine a false clean.

The TDG cap rule is the opposite lesson: a single F-grade file capping a
repository-wide grade is unusable at diff scale, where the question is whether
*this change* made something worse.

## Finding 5 — mutation testing is not in this build

The README's Features section documents `pmat mutate --target src/lib.rs`,
`--threshold 85` and `--failures-only`. The binary rejects the subcommand:
`error: unrecognized subcommand 'mutate'`. `perfection-score` mentions mutation
only as an aggregate input. Whatever ships that feature, it is not the released
default binary.

The same README states "identical surfaces" over 20 tools and then shows a
stdio `tools/list` returning 19 in the same section. Either number may be
stale. A parity claim of that kind needs a CI assertion, which is the rule this
repo already applies to its own CLI and MCP surfaces (ADR-0010 §2).

## Adapter sketch

PMAT would sit where the senses sit — producing facts, never a verdict — and
`facty-gate` would call it as a subprocess so the engine keeps its four
dependencies.

| PMAT output | Fact `type` | `subject` | `predicate` | `value` |
|---|---|---|---|---|
| `violations[].function` | `complexity` | `<path>#<fn>` | `cyclomatic` / `cognitive` | integer |
| `violations[].threshold` | `complexity-threshold` | `<path>#<fn>` | `<rule>` | integer |
| SATD entry | `debt-comment` | `<path>:<line>` | `kind` | `Requirement` / `Todo` |
| `vacuous-tests` | `test-vacuity` | `<path>::<test>` | `cannot_fail` | boolean |
| census `files_not_read` | `sensor-census` | `<path>` | `not_read` | reason string |

Each fact carries `source` = `pmat 3.47.1 <command>` plus the file span, so a
derivation traces back to the tool run. `observedAt` is stamped by the adapter;
no rule reads a clock.

Three rules could consume this, in order of expected value:

1. **New complexity regression** — a function the diff touches exceeds
   `baseline + N`, judged against `tdg baseline compare`, not an absolute.
2. **New vacuous test** — a test function added in the diff cannot fail. This
   is a mechanical companion to `hollow-test`, which today counts assertion
   calls by text.
3. **Unexplained debt** — a diff adds a `TODO`/`HACK` with no ticket reference
   while the PR description claims a completed fix.

Skipped files must produce no fact, so the rule cannot fire and the verdict
stays `unproven` rather than `ready`.

## Sensing sketch

`description_prompt` (rust/crates/facty-gate/src/sense.rs:269) sends the title,
the body truncated to 6000 characters, and the diff truncated to 6000
characters. Selection is by character position, so on a large diff the model
judges a prefix.

PMAT supplies structural weight for the same token budget: the changed
functions ranked by complexity, which of them no changed test touches, and the
debt comments inside the touched files. That replaces "the first 6000
characters" with "the parts of the change that carry behaviour". The census
also lets the prompt state which files were not analysed, so the model can
abstain instead of inferring from silence.

The prompt keeps asking one question about one diff. What changes is which
part of the change it gets to see.

## Feature sweep — what else is there

The binary lists more than sixty subcommands. Sorted by what Facty can use:

| Tier | Commands | Verdict |
|---|---|---|
| Sensors, mechanical, usable now | `analyze complexity`, `analyze satd`, `analyze vacuous-tests`, `analyze unrun-tests`, `tdg baseline compare`, `falsify`, `query -G` | facts, no model, deterministic |
| One measurement away | `analyze churn`, `analyze duplicates`, `analyze defects`, `analyze dead-code` / `reachability`, `comply check --format json`, `verify`, `parity` | test on the calibration corpus first |
| Other product's opinions | `repo-score`, `rust-project-score`, `popper-score`, `perfection-score`, `demo-score`, `brick-score`, `infra-score` | seven scoring scales; a composite index cannot be explained to a person, and rule 10 requires it |
| Competing orchestrator | `kaizen`, `oracle`, `enforce`, `roadmap`, `work`, `spec`, `scaffold`, `five-whys` | own commit authority, own phase model; read for ideas, do not bind |
| Copy the pattern, not the server | `serve`, `--mode mcp` | the one-registry/three-surface layout, already credited above |

### `query -G` (git history RAG)

TF-IDF plus reciprocal-rank fusion over git history, no neural embedding and
no network call, which is what makes it usable inside the VM egress allow-list
and compatible with the no-LLM-in-the-verdict-path rule. Build and search on
the FastAPI checkout: 1237 files, 947 functions, 500 commits, 2.7 s total,
45 ms for the history search.

Each hit returns the function span, name, TDG grade, Big-O, cyclomatic count,
churn count, clone count, call edges and the source lines. That is a
context-selection tool for the factory half — the repair agent asking "which
functions implement this concept, and which of them are hot" — and it is the
same selection problem the sensing sketch describes, with structural ranking in
place of character truncation.

Two caveats. It builds a 2.2 MB SQLite index at `.pmat/context.idx` inside the
target checkout (it writes its own `.gitignore` alongside, so the tree stays
clean, but the gate's worktree model assumes it only reads). And the ranking
mixes a quality opinion into retrieval: excellent for "show me a good example
of this pattern", wrong for "list every call site", because it optimizes
relevance rather than recall.

### `falsify`

`pmat falsify docs/SDLC.md` extracted 11 claims from the document: 4 survived,
7 could not be falsified, 0 were contradicted, with the unfalsifiable ones
named by line ("No security issues", "ADRs are complete and accurate").

This targets something the review gate cannot see today. `description-mismatch`
catches a claim the diff contradicts; it says nothing about a claim no diff
could ever contradict. Acceptance criteria made of unfalsifiable checkboxes are
the same defect one layer earlier, which is what AGENTS.md rule 9 asks of
release copy.

### `unrun-tests`

On this workspace it refused to produce a report: "no `cargo test` invocation
was resolved from .github/workflows and none was supplied with `--executed`;
with zero legs every test would be a finding". The tool declines rather than
returning zero.

That is the `unproven` semantics from the senses layer, implemented as a hard
error, and it is the strongest design precedent in the package. An adapter over
these commands must preserve it: a command that cannot see the evidence should
fail, not answer clean.

## Cost of depending on it

Sixty-plus commands, sixty-seven open issues, seven `PROJECT-STATE-v2.16x`
files in `docs/`, one vendor. Feature availability varies by build: `demo`,
`org`, `agent` and mutation are absent from the default binary. MIT licensed,
so there is no blocker there. Facts are only as good as the language coverage;
Python and Rust parsed cleanly here, which is the pair the gate needs first.

No crate dependency is proposed. Subprocess, optional, and a deps-log entry
before any code relies on it (AGENTS.md rule 8).

## Verdict

Worth building as an optional sensor. The per-function complexity facts are
cheap, deterministic, and in a shape the artifact model already has. The
regression baseline is the only form of the complexity rule that survives the
false-block measurement in Finding 2.

Three rule candidates come out of the sweep, in the order I would measure them:

1. **New complexity regression** — a touched function exceeds its baseline by
   more than N, judged against `tdg baseline compare`.
2. **New vacuous or unrun test** — a test added in the diff cannot fail, or no
   CI leg executes it.
3. **Unfalsifiable acceptance criterion** — the PR body claims a state of the
   world that no diff could contradict.

`query -G` belongs to the factory half rather than the gate: it is a context
selector for a repair or escalation agent, and its ranking is not built for
recall.

Next step is a rule candidate measured on the calibration corpus, not a
wiring: take the last N merged PRs, run complexity, vacuous-tests and falsify
over each head, and count how many merged changes each rule would have blocked.
Anything above zero needs a narrower rule before it can gate.
