# Rust versus Go — capability, developer experience and CI

**Date:** 2026-12-14 · **Status:** research comparison on `main`; no decision, no
port · **Companions:**
[go-dependencies-2026-12-14.md](go-dependencies-2026-12-14.md) (the module
survey), [go-spike-2026-12-14.md](go-spike-2026-12-14.md) (five claims measured
in code), [rust-factory-evaluation-2026.md](rust-factory-evaluation-2026.md)
(the original ecosystem comparison)

The question is whether every capability on `main` can be built in Go, and what
it costs where the ecosystem is thin — scored twice, once for the person writing
the code and once for the pipeline that has to run it.

**A corrected premise.** LadybugDB is gone: no crate references `lbug`, `kuzu` or
`duckdb`, and `facty-engine` states that facts live in per-run in-memory indexes
with "no query engine and no resident state". ADR-0019 and rule 12 of `AGENTS.md`
still describe an embedded graph view, so those two documents are stale on the
point. Constraint solving is the only cgo wall left.

## The measurements this rests on

| Fact | Value | Where |
|---|---|---|
| Warm workspace test cycle, Rust | 15.4 s | `cargo test --workspace`, this machine |
| Warm full test cycle, Go | 0.66 s | `go test ./...`, 1.08 s from a cleared cache |
| Cold build, Go spike | 1.52 s | `go build ./...` after `go clean -cache` |
| Warm single-crate test, Rust | 0.54 s to 1.26 s | `facty-model`, `facty-engine` |
| Lifetime annotations in the workspace | 21 | no borrow-checker friction to speak of |
| `unwrap` or `expect` in production code | about 38 | against roughly 800 in tests |
| `#[derive(...)]` in the workspace | 174 | how much of the model is macro-generated |
| `Option<` in the workspace | 380 | absence is a type here, not a zero value |

## The capability table

DX is the person writing and reading the code. CI is the pipeline, including
supply chain, scanning and release. A tie means the work is the same either way.

| # | Capability | DX | CI | Note |
|---|---|---|---|---|
| 1 | Artifact model, types as schema gate | Rust | Tie | absent fields are a decode error, not a zero value |
| 2 | JSON Schema derived from the types | Tie | Rust | derive is less work; a generated file is more reviewable but can go stale |
| 3 | Canonical JSON for signatures | Tie | Tie | both need care; proven on nine bundles |
| 4 | Ed25519 sign and verify | Go | Go | standard library, nothing to audit or version |
| 5 | SHA-256 content hashes | Tie | Tie | |
| 6 | PKCS#8 PEM keys | Go | Go | stdlib for the common case |
| 7 | Deterministic chain, prune, rank | Tie | Tie | hand-written in both; no crate involved |
| 8 | Exhaustive condition and action variants | Rust | Rust | accepted: Go needs a test over the declared constants |
| 9 | Byte-identical verdict across runs | Rust | Rust | accepted: one sorting render path in Go |
| 10 | Purity invariant enforced by a test | Go | Go | `go list -deps` is shorter than a bespoke cargo check |
| 11 | Cases, reviews and tree as files in git | Tie | Tie | |
| 12 | Git refs, worktrees, branches, changesets | Tie | Tie | subprocess `git` in both; go-git cannot do worktrees |
| 13 | Bounded subprocesses, groups, timeouts | Go | Go | stdlib versus a dedicated crate |
| 14 | Unified diff parsing | Tie | Tie | |
| 15 | Mechanical rules over the diff | Tie | Tie | both RE2 |
| 16 | Ontology load and `problems()` | Rust | Rust | absence is the type-level problem from row 1 |
| 17 | Sensing client, cache, ledger | Tie | Go | one fewer third-party HTTP dependency |
| 18 | Mechanical analyser | Tie | Tie | a library in-process on both sides; see the analyser section |
| 19 | Reason registry | Tie | Tie | plain data |
| 20 | Claims, falsifiers, survivors | Rust | Tie | a claim is naturally an enum |
| 21 | Ops registry feeding CLI and MCP | Go | Go | one table, and the MCP SDK does the rest |
| 22 | MCP server on stdio | Go | Go | official SDK, actively released |
| 23 | Run loop, attempts, stall detection | Tie | Tie | |
| 24 | Hook handler for a harness protocol | Tie | Tie | JSON in, JSON out |
| 25 | Adopt, calibrate, interview, spec | Tie | Tie | |
| 26 | Dashboard, migrations, jobs | Go | Go | `laravel/go` at parity, plus pgx, sqlc, goose, templ |
| 27 | Snapshot tests over verdicts | Rust | Rust | `insta` has no equal; Go owns its differ |
| 28 | Lint and quality ratchet | Tie | Go | clippy is deeper; `go vet` is faster and zero-config |
| 29 | Distribution and install | Go | Go | one command per target, no cgo, no musl toolchain |
| 30 | Constraint solving past guards | Rust | Rust | `good_lp` or `z3` against cgo or subprocess in Go |
| 31 | Compile and test loop | Go | Go | 0.66 s against 15.4 s, measured |
| 32 | Test reliability under parallelism | Go | Go | a workspace snapshot test of this repo fails under parallel load; Go runs packages in parallel with cached results and a race detector |
| 33 | CI action currency | Tie | Go | `setup-go`, `golangci-lint-action`, `govulncheck` and `goreleaser` are first party; Rust's `rust-toolchain` and `rust-cache` are third party and one maintainer each |
| 34 | Supply-chain scanning | Tie | Go | `govulncheck` is official, and the checksum database is on by default; Rust needs `cargo-audit` and `cargo-deny` |
| 35 | Coverage and fuzzing | Tie | Go | `go test -cover` and `go test -fuzz` ship with the toolchain; Rust needs tarpaulin and cargo-fuzz |
| 36 | Release automation | Tie | Go | GoReleaser is mature; `cargo-dist` is younger |

## The tally

| Lens | Rust | Go | Tie |
|---|---|---|---|
| Developer experience | 7 | 10 | 19 |
| CI and supply chain | 6 | 16 | 14 |

The capability set survives either way; 14 rows are the same work in both
languages because facty's hard parts were never crates.

## Where Rust still wins on DX, and why it is narrow

Six of the seven DX rows are the features measured above: required fields,
exhaustive variants, ordered output, and the schema derived from the type. One is
`insta`, one is constraint solving. The first four are the same underlying
feature seen from different angles, and three of them are the rows already
accepted or handed to a generator.

The seventh, row 20, barely counts: a claim as an enum is nicer than a claim as a
struct with a tag, but the engine's claim types are small and few.

So the honest DX read is that Rust's advantage is one feature deep — algebraic
data types — and Go's is spread across the whole working loop: build and test
speed, stdlib reach, no lifetimes, generated MCP plumbing, and a dashboard stack
that is no longer the weak corner it was before `laravel/go`.

## Where Go wins on CI, and why it is structural

Rows 33 to 36 are not about taste. The Go toolchain owns its own CI path:
`actions/setup-go` is in the official actions organisation and caches modules
itself, `govulncheck` comes from `golang.org/x/vuln`, coverage and fuzzing are
subcommands, and GoReleaser is the release tool everyone uses. Rust's equivalent
chain is a set of third-party actions, two of them load-bearing and one
maintainer each, installed through `cargo install` or `cargo binstall`.

Add the measured loop, 0.66 s against 15.4 s at workspace scale, and the CI
picture is a pipeline that fits an agent-driven loop: cheap to run often, and
built from parts the language team maintains.

Rust's six CI wins are rows 2, 8, 9, 16, 27 and 30. Two are accepted, two would
be covered by the generator, one is `insta`, and one is constraint solving.

## The borrow checker is not in this comparison

Twenty-one lifetime annotations across the workspace. The engine is pure
functions over owned documents rather than a graph of borrowed views, so
ownership almost never shows up. The rows above are about sum types, one derive
macro, one library guarantee and two ecosystems.

Go's pointers are as explicit as `Option` at the point of use. The difference is
that a dereference is checked at run time and an `Option` before the code
compiles, unless somebody writes `unwrap`. That escape hatch matters: about 38
`unwrap` calls in production code against 800 in tests, so the guarantee has
always been partly a discipline.

## Codegen is a better answer than reflection

The first draft of row 2 proposed a reflection walker. A generator is stronger,
and on one axis it beats the derive.

`#[derive(JsonSchema)]` runs inside the compiler, so the schema cannot drift, and
nothing can read it before the program starts. A generator emits a `.go` file,
which puts the schema in a diff a reviewer can read, makes a field change visible
as a schema change, and lets the Go schema be compared against the Rust one while
both implementations exist. It fails the build rather than the first marshal, and
costs nothing at run time.

The prices are real: generated code is committed or regenerated in CI, it needs a
`go:generate` line, and staleness becomes the failure mode rather than drift. The
mitigation is already the shape of row 28 — `go generate` followed by
`git diff --exit-code` inside the lint task, which makes a stale schema a build
failure instead of a review hazard.

One generator can cover the schema, the exhaustive switches over variant
constants, the absent-versus-zero decoders, and the MCP tool schemas from the ops
registry. That is one mechanism standing in for the three rows Rust wins on types.

## What would have to be true to switch

Every guarantee Go gives up is recoverable, and each recovery is a piece of
maintained machinery rather than a compiler setting: a pointer convention, a
decode test per artefact, a variant test over the declared constants, one sorting
render path, and a generator. Row 9 in particular changes a rule rather than a
detail, because rule 1 names determinism as an invariant of the verdict.

The trade is therefore not capability against capability. It is whether the
invariants should live in the type system, where forgetting them does not compile,
or in the repository's own checks, where forgetting them fails a pipeline. The CI
lens pushes toward the second; the product's claim about invariants holding when
nobody is watching pushes toward the first.

## The analyser, settled on both sides

The gate shells out to `pmat` today. Both stacks have a library that replaces it
in-process, which matters here because the analyser emits facts the ontology
consumes directly rather than producing a report a person reads.

| | Rust | Go |
|---|---|---|
| Library | `mozilla/rust-code-analysis` | `richardwooding/codemetrics` |
| Shape | Rust library and CLI, tree-sitter based | Go library, CLI and GitHub Action |
| Metrics | cyclomatic, cognitive, Halstead, maintainability index | cyclomatic (McCabe) and cognitive (SonarSource), in one pass |
| Languages | Rust, Go, Python, TypeScript, JavaScript, Java, C, C++, C# — **no PHP** | the same families plus **PHP**, Ruby, Scala, R, MATLAB, Perl, Swift |
| Cost | values differ from McCabe and the SonarSource paper | five stars on a six-month-old single-author project, and tree-sitter arrives through cgo |

Two consequences follow. Any switch re-baselines every ceiling in
`cargo xtask lint`, because the definitions differ from `pmat`'s; the ratchet is
re-measured rather than copied, and a spike comparing per-function numbers on this
repository comes before either choice. And `codemetrics` covers the whole target
language set while `rust-code-analysis` does not, so if PHP is required the Rust
side needs a second analyser and the Go side does not.

## Final assessment

Greenfield only, weights explicit, scores from 0 to 10:

| Axis | Weight | Rust | Go | Rust pts | Go pts |
|---|---|---|---|---|---|
| Capability fit | 25% | 8.5 | 8.5 | 2.13 | 2.13 |
| Developer loop | 20% | 6.0 | 8.5 | 1.20 | 1.70 |
| CI and supply chain | 20% | 6.5 | 8.5 | 1.30 | 1.70 |
| Web and Postgres | 20% | 8.0 | 8.5 | 1.60 | 1.70 |
| Product thesis | 15% | 9.0 | 7.0 | 1.35 | 1.05 |
| **Total** | | | | **7.58** | **8.28** |

**Go 83 · Rust 76.** The ordering has held through six framings of the question:
this codebase as it stands, greenfield, with a web axis, with both Datalog stacks
complete, with the matcher owned on both sides, and with the analyser settled.
Treat the ordering as the finding and the size as indicative, since the weights
are judgement rather than measurement.

What remains is a division rather than a close call. Rust wins the axis about
correctness of the artefact and the axis about invariants; Go wins the two about
throughput. The margin is `loop + CI` against `capability + thesis`.

Three things would move it. A cgo-free analyser covering all six languages raises
Go's CI score back to 9.0. The matcher reaching ADR-0028's step three, where
mutability and retraction arrive, is where Rust's friction would show. And sum
types landing in Go would close the thesis gap fastest of all, because most of
Rust's remaining lead is algebraic data types seen from four angles.
