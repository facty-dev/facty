# The cleanroom port to Go

**Date:** 2026-12-15 · **Status:** plan on branch `feat/go-port`; nothing built,
nothing deleted · **Worktree:** `/Users/chart/code/facty-go`

The product today is 46,192 lines of Rust in eleven crates, with a Cargo
workspace, an `xtask` binary, eight workflows and seven shell scripts around it.
This plan rebuilds the domain model and the reasoning system from the documents
that describe them, in Go, on the Laravel-for-Go stack, and replaces the Rust
toolchain with the Go one.

The order matters: the new implementation has to reproduce the bytes the old one
produced before the old one is deleted. Nothing here is a translation of Rust
into Go.

## 1. What cleanroom means here

The word already has a meaning in this repo, from ADR-0005: the SmolVM +
TerminusDB + pydantic-ai stack of 2025. That document is stale (its own
`CLEANROOM-METHOD.md` refers to modules deleted on 2026-12-10), so this plan
uses the word for the method of the port and not for that stack.

| Source | Its standing |
|---|---|
| [REASONING-SYSTEM.md](REASONING-SYSTEM.md), [STACK.md](STACK.md), ADR-0024 to ADR-0036 | the specification. Read first, in full |
| the Rust tree (`crates/`) | evidence: it produced the pinned bytes the port must reproduce, and its tests state properties worth restating |
| the Python tree | gone since 2026-12-10; not consulted |

REASONING-SYSTEM.md states the premise in its opening lines: *"Language- and
dependency-agnostic: this document names **roles**. … which language implements
them is a separate question and none of the structure below depends on the
answer."* STACK.md was written to be the map for exactly this job, and carries
the three-way distinction the port is judged by:

> | **invariant** | The property is the system. A port that does not have it is a different system, whatever the language. |
> | **contract** | The *role* is invariant; the component filling it is not. A port must produce the same guarantees from something. |
> | **pick** | This ecosystem's choice. Swap it and re-read the contract beside it. |

STACK.md also carries a sixteen-item acceptance list and a landmine list. Those
two are the port's test plan, so the definition of done is: every invariant
holds, every contract has a component behind it, and the sixteen items pass in
Go with the Rust tree deleted.

## 2. The decision this reverses

[rust-factory-evaluation-2026.md](research/rust-factory-evaluation-2026.md)
records Go as "compared and rejected with reasons". Its verdict sentence:

> Rust is the right answer to "the compiler verifies the artifact and ontology
> model." The evaluation keeps Rust because the second sentence is the premise.

Three things have happened since. The
[Go spike](research/go-spike-2026-12-14.md) measured two of the claims that
verdict rests on and found both hold, concluding *"If a future artefact model
keeps every optional field optional, and every render path sorts at the
boundary, Go's cost is ceremony rather than correctness."* The
[dependency survey](research/go-dependencies-2026-12-14.md) corrected five of
the evaluation's claims, one of which (`laravel/go` now exists as an official
sibling of the `laravel-rust` in use) removes its full-stack argument. And the
PO has directed the port.

So the reversal needs recording rather than arguing: an ADR supersedes the
verdict paragraph, the evaluation keeps its text and gains a dated `## Update`
block, and the spike's status line stops saying nothing is merged. Appendix A
carries the ADR text; promoting it to `docs/adr/0037-the-port-target-is-go.md`
is a person's edit, because decision artifacts are inputs for a coding agent.

One prerequisite falls out of this. The ontology the gate judges with claims a
source tree of `{.agents/**,crates/**}` and no Go language, so a Go changeset
arrives unclassified and can only be judged `unproven`. That is the ratchet of
[ONTOLOGY-LAYERS.md](ONTOLOGY-LAYERS.md) applied to this repo, and it is stage 0
below: **the port cannot be gated until the gate has been taught Go.**

## 3. The stack

Versions are the ones the survey checked on 2026-12-14. Go 1.27.5 is installed
on this machine.

| Role | Pick | Version | Why | What to watch |
|---|---|---|---|---|
| Language, build, tests | Go module + `go test` | 1.27 | one command per target, static binary | none |
| Dashboard framework | `go.laravel.com` (Laravel for Go) | v0.3.0 | official sibling of the `laravel-rust` in use, released the same day | pre-1.0, 151 open issues; STACK.md already rates the dashboard a **pick**, "the layer most worth swapping" |
| Postgres | `jackc/pgx/v5` | v5.13.0 | the default driver, pinned by the framework | single maintainer |
| Migrations | the framework's own | — | `goose` would duplicate them | — |
| Views | `html/template` | — | the framework ships no template engine | no `templ`; it would replace the view layer |
| Logs | `log/slog` | — | stdlib | — |
| Tracing | `go.opentelemetry.io/otel` | v1.48.0 | monthly releases, inherited from the framework | — |
| Signatures | `crypto/ed25519` + `encoding/json` | — | 9 of 9 packs verified in the spike, no dependency | canonical bytes are the whole contract; see §5 |
| HTTP client | `net/http` | — | replaces `ureq`; retry and backoff are ours | 240 s timeout and `http_status_as_error` behaviour must be reproduced, not assumed |
| Router | `net/http` ServeMux | 1.27 | method and wildcard patterns since 1.22 | none |
| git | `git` as a subprocess | — | `go-git` v5 marks `git-worktree` unsupported and v6 offers it only experimentally; facty commits in linked worktrees | keep the existing shelling-out |
| GitHub | `google/go-github/v93` | v93.0.0 | — | v89→v93 shipped in four months, each a new import path: pin it |
| MCP | the spike's ~70-line JSON-RPC server | — | 4 methods over the registry; no dependency | `modelcontextprotocol/go-sdk` v1.9.1 if the protocol surface grows |
| YAML / TOML | `go.yaml.in/yaml/v4`, `pelletier/go-toml/v2` | v4.0.0, v2.4.3 | `gopkg.in/yaml.v3` is frozen | needed only to read `.vibe/config.toml` and the policy artifacts |
| Lint | `golangci-lint` v2 | — | see §8 | not installed on this machine yet |
| Vulnerabilities | `govulncheck` | — | replaces `cargo-audit` | |

Three slots have no library, and the port answers each by removing the need:

| Slot | Rust | The Go answer |
|---|---|---|
| JSON Schema from the types | `schemars` derive | the schema becomes an **artifact**, and a test holds the structs to it. STACK.md's own words: *"the contract is a schema the types derive from."* The dependency inverts |
| Snapshots | `insta` | `internal/snaptest`, about a hundred lines, golden files under `testdata/` |
| CLI parsing | `clap` derive | nothing: the ops registry is the declaration, and `facty --help` renders from it |

### Considered: Halogen for the dashboard

[halogenhq/halogen](https://github.com/halogenhq/halogen) (MIT) is an admin-panel
framework for Laravel Rust and Laravel Go, named and scoped after Filament:
resources, forms, tables, infolists, actions and pages declared in typed Go,
each record guarded by a policy, drawn by a React renderer that ships as the
package `halogenhq.dev/halogen/react`. Read on 2026-12-15 from the repository
and the Go docs at
[halogenhq.dev/go/docs/main](https://halogenhq.dev/go/docs/main), which run to
some 250 pages with an index at `llms.txt`.

What the docs state about the build: Go 1.27 or later and `go.laravel.com`
v0.3.0 or later, the framework version this plan picks; PostgreSQL, MySQL,
MariaDB or SQLite; and the renderer's assets are embedded in the application
binary and served by it, so Node.js is needed only to build the application's
own frontend, themes or asset modules. That sits inside ADR-0011's
no-runtime-egress constraint, which ADR-0023 carried forward.

Three facts decide how far it should go.

| Fact | Consequence |
|---|---|
| The compatibility page, in its own words: "The Go module carries no release tag until the Go edition reaches the Rust edition's features. Until then, `go get` resolves a pseudo-version of the repository's `main` branch, and any commit may change public APIs." Only the crates and the npm packages are tagged, at 0.3.0 | a pseudo-version pin with no API promise, stacked on a pre-1.0 framework |
| It draws a single-page application from a schema the server sends | taking it takes the Inertia escape hatch ADR-0023 kept unused; AGENTS.md keeps the `inertia-frontend` skill out of the tree for that reason |
| Resources bind controls to model fields and write through them | ADR-0025 says the projection is derived and replaced wholesale: "Nothing writes a projection row by hand." The tables Halogen draws best are the ones that rule forbids it to edit |

Where it fits, screen by screen:

| Screen | Halogen |
|---|---|
| needs-you queue, reviews list, packs, inbox, strategy list | a resource with a read-only policy and a table. The fit is direct |
| the judgement document, ten named sections of prose | infolists (`KeyValueEntry`, `RepeatableEntry`, `CodeEntry`), or a custom page. The docs' custom page is a React component registered through an asset module with typed props and handlers, so that route costs frontend code |
| the strategy map, the interview | neither is a table nor a record: custom pages, at the same cost |
| answering a question, accepting a slice | an action, which the docs give a policy check, a confirmation and a result. The write belongs in the ops registry either way |

Two things speak for it beyond the screens. It runs on the framework version
this plan already picks, so it changes no other row of §3. And a panel mounts as
one `laravel.Package`, so a page that is not a resource stays `html/template` in
the same application; the docs say the application's other routes "can remain
separate". That gives stage 8 three options rather than two: templates
throughout, a panel throughout, or a panel at `/admin` beside server-rendered
pages for the judgement document.

Recommendation: take it at stage 8 for the list and detail screens, with a
read-only policy on every projection resource and the writes routed through
ops. Keep the judgement document and the strategy map server-rendered until a
custom page earns its frontend code. Pin the pseudo-version when stage 8 starts,
vendor it, and re-read the docs there, because the module's public API may move
between commits. ADR-0020 is what keeps that reversible: the ops registry is
the contract, and the UI is not.

**Decided (PO, 2026-12-16): adopt it for the dashboard.** The module is pinned
by pseudo-version (`v0.0.0-20261216010357-485c130db611`), the proxy still lists
no tags, and the docs' warning stands: any commit may change public APIs. The
CRUD screens are for the OST the tree holds today — goal (1), opportunities
(23), solutions (2), experiments (8), and evidence attached to nodes — with
writes routed to the tree operations rather than to a projection row, because
the tree is one committed document whose invariants are between nodes (ADR-0025
says nothing writes a projection row by hand).

The CLI row is worth stating as a design decision. Today `clap` declares 31
subcommands and `ops.rs` declares 16 operations, which is the same operation
declared twice. In Go the registry is the only table: `os.Args` is matched
against each op's `cli` path, the commands that are not operations are one
switch, and the drift between two declarations stops being possible.

## 4. The tree

One module at the repository root, `internal/` for everything but the
entrypoints (Go's convention for an application; `pkg/` has nothing to offer a
program that ships binaries) and `cmd/` for the three binaries. The `go/`
spike is deleted in stage 1, its five probes carried over as package tests.

```
go.mod                    module facty.dev/facty, go 1.27
cmd/facty/                the one product binary: dispatch from the ops registry
cmd/facty-serve/          the dashboard (laravel/go)
cmd/facty-dev/            replaces `cargo xtask`
internal/model/           artifacts, the schema as data, canonical JSON
internal/engine/          the matcher, three modes, the agenda order
internal/pack/          ed25519, keys, trust
internal/gate/            ontology, diff, facts, decide, judgment, order, prior, index
internal/store/           the .facty/ stores
internal/git/ forge/ author/
internal/db/              the projection (pgx)
internal/web/             routes, handlers, views
internal/snaptest/        the golden-file differ
testdata/                 golden renders, corpus fixtures
```

The crate-to-package mapping is near one to one, because the crate split was
drawn along questions rather than build units:

| Crate | LOC (src) | Go package |
|---|---:|---|
| `facty-model` | 2,062 | `internal/model` |
| `facty-engine` | 922 | `internal/engine` |
| `facty-pack` | 977 | `internal/pack` |
| `facty-store` | 2,348 | `internal/store` |
| `facty-git` | 291 | `internal/git` |
| `facty-gate` | 11,577 | `internal/gate` |
| `facty-author` | 641 | `internal/author` |
| `facty-forge` | 812 | `internal/forge` |
| `facty-cli` | 9,135 | `cmd/facty` + the ops table |
| `facty-serve` | 7,762 | `internal/web` + `cmd/facty-serve` |
| `xtask` | 617 | `cmd/facty-dev` |

## 5. What Go changes in the design

The spike measured five differences, and each one becomes a rule the port
follows rather than a surprise it meets.

| Measured difference | The rule |
|---|---|
| `{}` and `{"runner":""}` decode to the same value unless the field is a pointer | every optional field is a pointer, including nested structs (`Source *Source`); one `validate` function reports what is absent, and the reader pays the nil check |
| a map render gave 6 distinct outputs in 200 runs; a sorted render gave one | no map is the accumulation type for anything rendered; every boundary sorts, and a 200-run byte-equality test guards each one |
| a missing condition branch is a run-time error, not a build failure | one `Kind` discriminator, one `validate`, and a test that parses the whole package (the spike's scan read one file) so a new constant with no branch fails |
| the engine's purity test is a dependency test | the same test in Go: the engine package may not import `net`, `os/exec`, `time`, `context`, `math/rand`. `context.Context` is a clock and a deadline by other names |
| Ed25519 and JSON-RPC are free | take them from the standard library; a dependency that replaces thirty lines is a liability |

Two more rules, from the docs rather than the spike:

- **Time is data.** Engine functions take a time argument or none. Mechanical
  facts carry no timestamp, which is what makes two runs over one tree
  byte-identical.
- **Concurrency stops at the edge.** The engine runs on one goroutine.
  Parallel work (sensing, embeddings, index builds) merges its results in a
  sorted order so the outcome does not depend on completion order.

The canonical-bytes rule deserves its own line, because it is the one place the
spike found interop is free and the trap is not. The spike verified all nine
packs with `encoding/json` once HTML escaping was off and number literals were
preserved. Go 1.27 ships `encoding/json/v2` stable and its defaults differ from
v1's. The canonical writer therefore owns escaping, key order and number
rendering explicitly, and a test asserts it against the nine committed
signatures. No call path may rely on the default of whichever JSON package it
imports.

## 6. The stages

Ten stages. Each one names what it replaces, what it is measured against, and
the exit criterion. The order is by dependency: the engine before the gate,
the gate before the dashboard, the dashboard before the deletion.

| # | Stage | Replaces | Exit criterion |
|---|---|---|---|
| 0 | the gate learns Go | — | `gate` on a Go-only diff returns a real verdict, not `unproven`; `.facty/ontology.json` names a `go` layer with runner `go test ./...` and assertion spelling `t.Error`, `t.Fatal`, `t.Errorf`, `t.Fatalf` |
| 1 | the model, fresh | `facty-model` | every artifact under `packs/` decodes into its type and re-encodes to the same document, with nothing invented and nothing dropped; absent and empty stay distinct; the nine signatures and every `contents` hash verify |
| 2 | the engine, fresh | `facty-engine` | byte-identical decisions over `tests/gate-corpus/` and the pack fixtures; the four ADR-0028 §6 invariants each a test; purity test passes; agenda order stable under a shuffled insertion of the same facts |
| 3 | the judgment, fresh | `facty-gate/src/judgment.rs`, `order.rs` | ten sections render; an empty section says it is empty; one rendering feeds comment, CLI and card; replaying a decision yields the same action set byte-identical |
| 4 | packs | `facty-pack` | 9 of 9 verify with `crypto/ed25519`; a tampered manifest fails naming the claim that failed; `~/.facty/keys` written by Rust is readable and vice versa |
| 5 | the one model client | `facty-gate/src/sense.rs` | a replay from the committed cache costs nothing and writes no ledger line; a miss without `live` is `unproven` naming the 16-hex key; the prompt hashes to the same cache filename the Rust cache already holds |
| 6 | the gate proper | `facty-gate` | the six corpus cases reach the verdicts pinned in their `expected.json`; an exemption appears in explanations and never in reasons |
| 7 | the surfaces | `facty-cli` | the ops parity test: the tool list equals the registry, both surfaces return the same bytes, the merge verb is not on the list, the spend cap refuses before the handler runs |
| 8 | the dashboard | `facty-serve` | every row a page shows resolves to a document; a stale projection says so; no request handler calls a model |
| 9 | the rest, then the flip | store, git, forge, author, index, `xtask`, the workflows | `cargo` appears nowhere in the tree; `go build ./... && go test ./...` is the whole build; the selftest replays every signed pack |

Notes that decide whether a stage can be called done:

- **Stage 0 is the only one that touches Rust.** It adds exactly one thing: a
  row for Go in the ontology, with the Go tree in its source patterns and the
  `_test.go` files in its test patterns. Everything after it is judged by the
  gate it makes possible, which is the dogfood worth having.
- **Stage 1 found two byte forms, not one.** Measured over the nine packs:
  every `contents` entry in a manifest is the sha256 of the file *as stored*,
  pretty-printed whitespace included (101 of 101), while the signature covers
  the manifest's canonical bytes — sorted keys, no whitespace, no HTML
  escaping. Conflating the two fails a verify on a file nobody touched, so both
  live in `internal/model` with the difference written down, and the round trip
  is a semantic one: the artifacts are not signed in their pretty-printed form.
- **Stage 1 inverts the schema dependency.** The artifact schema is the
  contract, and the structs are one reader of it, so the schema ships as data
  in the pack and a drift test walks the struct fields. This removes `schemars`
  from the port instead of finding it a substitute.
- **Stage 2 is the whole reasoning system.** One matcher, two indexes over one
  rule set, closure, the eight operators and the measures table, stratified
  negation checked at load, constraints, the rank arithmetic, questions as a
  lifecycle. It is 922 lines of Rust plus its tests, and it is the stage where a
  mistake is expensive later.
- **Stage 5's exit criterion is the shared cache.** The cache key
  `backend|provider|model|text|prompt` is what makes a replay honest, and the
  committed cache directory already holds entries written by Rust. A Go
  implementation that does not hash to the same filenames re-pays for every
  prompt in the corpus, so this is a test rather than a hope.
- **Stage 8 leaves the rendering layer open.** The handlers return a view model;
  `html/template` renders it in this plan and Halogen would render the same
  model from §3 if the PO takes the Inertia escape hatch. The exit criterion
  names the model, not the template.
- **Stage 9 puts the Go parser in the index.** `syn` is named as "the one
  structurally load-bearing Rust dependency", and Go's `go/ast` and `go/parser`
  are in the standard library, so the index for a Go tree needs no dependency
  at all. Indexing Rust repositories is then a decision the port makes
  differently rather than a gap it inherits; it is not on the twelve-stage path.

## 7. How the new implementation is proved

Three oracles, in decreasing order of authority.

1. **Pinned bytes.** `tests/gate-corpus/*/expected.json`, the pack fixtures
   and the insta snapshots are what the Rust implementation produced. A stage is
   green when Go produces the same bytes from the same inputs.
2. **A differential run.** A script runs both binaries over the corpus and
   diffs the decisions. It exists from stage 2 until stage 9, and it is how a
   divergence gets found while both implementations are alive.
3. **The invariants as tests.** STACK.md's sixteen acceptance items, the ten
   section rule of ADR-0035, the four invariants of ADR-0028 §6, the rejection
   list of ADR-0029, and the five evidence classes of ADR-0034 each become a Go
   test that states the property rather than the current output.

The 514 Rust tests are not ported. Some state a property; those are restated.
The rest are pinned output, which category 1 already covers.

Two new test kinds are available in Go and worth using:

- **Fuzz targets** for the unified-diff grammar and the canonical JSON writer.
  Both are parsers over hostile input, and neither had a fuzzer before.
- **A source-scanning test** for the condition vocabulary and the ops registry,
  built on `go/parser` over the whole package. It replaces the exhaustiveness
  the Rust compiler gave for free, and the spike's version already showed it
  works, with one limitation (it read a single file) the port removes.

## 8. The toolchain it replaces

| Rust | Go |
|---|---|
| `Cargo.toml`, `Cargo.lock` | `go.mod`, `go.sum` |
| `rust-toolchain.toml` | the `go` and `toolchain` lines in `go.mod` |
| `cargo fmt`, `cargo clippy -- -D warnings` | `gofmt -l`, `go vet`, `golangci-lint run` (errcheck, staticcheck, govet, ineffassign, unused) |
| `pmat analyze complexity`, `pmat analyze satd`, with the ratcheted ceiling | the same two checks as linters: `gocyclo` and `gocognit` at the same ceilings, `godox` for self-admitted debt |
| `cargo audit` | `govulncheck ./...` |
| `insta` | `internal/snaptest` |
| `cargo xtask` | `go run ./cmd/facty-dev`, same task names |
| `.cargo/config.toml` alias | gone; the tool directive in `go.mod` replaces it |
| `dtolnay/rust-toolchain` + cargo cache in 8 workflows | `actions/setup-go` + the module cache, same jobs |
| `./facty`, 70 lines, newest-of-release-debug wins | the same script against `bin/facty`, keeping `FACTY_BIN` and the newest-wins rule, because the reason for it (an MCP child inherits twelve environment variables and no `FACTY_BIN`) has not changed |
| the `FACTY_*` environment and the `FACTY_SENSE` values | unchanged, deliberately: they are the contract a harness leans on |

Two habits carry over. Rule 8 applies to the Go modules exactly as it did to the
crates: read the full docs of the handful the port takes (`laravel/go`, `pgx`,
`go-github`) and log them in `deps-log.md` before building on them — the survey
says as much in its closing section. And the tools themselves are declared in
`go.mod` with a `tool` directive rather than installed by hand, so a checkout
builds and lints itself.

CI gains one flag the Rust suite never needed: `go test ./...` runs packages in
parallel, so golden files are read-only in tests and `-race` runs in CI. The
failure the spike recorded — a snapshot test panicking under workspace
parallelism — is the thing this rule keeps from being inherited.

## 9. What is given up

The evaluation was right about one thing and the port should say so plainly: Go
does not give the compile-time guarantee that the artifact and ontology model
hold together. The mitigations above are tests, and tests can be deleted where
a type cannot.

The other measured costs are ceremony: a pointer per optional field, a nil
check per reader, a sort at every boundary, a validator beside every sum type.

One wall is real and unchanged: every credible constraint solver in Go is cgo
or a subprocess. It does not apply to the code as it stands — no crate
references a solver, and `facty-engine` depends on the model, `serde_json` and
`sha1` only, so the constraint layer today is guards. The port keeps that
shape, records the limit, and treats "constraints grow past guards" as the
condition that reopens the decision. That is the sentence in the evaluation
worth preserving.

## 10. Risks

| Risk | What the plan does about it |
|---|---|
| `laravel/go` is v0.3.0 with 151 open issues | handlers stay thin; the dashboard is the layer STACK.md already calls the most swappable |
| two implementations alive for stages 1 to 9 | the Rust tree takes no new features; a bug found there during the port is fixed only when it blocks a stage |
| the gate cannot judge Go before stage 0 | stage 0 comes first and it is small |
| the port branch was cut before two commits landed on `feat/reasoning-system` | the branch is fast-forwarded onto them, so this worktree carries `STACK.md` and the interview work the plan cites |
| the Go picks are one maintainer deep each | pin exact versions; vendor the symbolic modules |
| package-level test parallelism vs golden files | golden files read-only, `-race` in CI |
| the dashboard's rendering layer is an open decision (templates, or Halogen through Inertia) | handlers return a view model, so either answer lands at stage 8 without touching the reasoning |
| stages 5 and 8 spend tokens | the suite runs `FACTY_SENSE=cache`, and the spend cap is an ops-registry test |

## 11. The first three slices

1. **The gate learns Go.** One ontology row: source `{cmd/**,internal/**}`, test
   `**/*_test.go`, runner `go test ./...`, assertion `t.Error`/`t.Fatal`. Proved
   by running the gate over a Go-only diff and reading a verdict that is about
   the change.
2. **The model, fresh.** `go.mod` at the root, `internal/model`, the schema as
   data, the canonical writer, and the spike's five probes carried over as
   package tests.
3. **The engine, fresh.** `internal/engine` with the four ADR-0028 invariants,
   the purity test and the shuffled-insertion order test.

## Appendix A — ADR-0037, draft

> # ADR-0037 — the port target is Go
>
> **Status:** proposed · **Date:** 2026-12-15
>
> ## Context
>
> [rust-factory-evaluation-2026.md](../research/rust-factory-evaluation-2026.md)
> compares Rust with Go and keeps Rust on one premise: that the compiler
> verifies the artifact and ontology model. That document's comparison was
> written before three measurements existed. The
> [Go spike](../research/go-spike-2026-12-14.md) measured the absent-versus-zero
> and determinism claims and found both hold with pointer fields and boundary
> sorting; the [dependency survey](../research/go-dependencies-2026-12-14.md)
> corrected five of the evaluation's claims and recorded that `laravel/go` now
> exists as the official sibling of the `laravel-rust` in use.
>
> ## Decision
>
> The port target is Go, on the Laravel-for-Go stack. The domain model and the
> reasoning system are implemented freshly from
> [REASONING-SYSTEM.md](../REASONING-SYSTEM.md) and [STACK.md](../STACK.md)
> rather than translated, and the Rust tree is deleted once the new
> implementation reproduces the pinned bytes.
>
> ## What is accepted
>
> Exhaustiveness of the artifact model is a test rather than a build failure;
> every optional field is a pointer; determinism is the code's job at every
> boundary; constraint solving past guards would mean cgo, and the constraint
> layer stays guard-shaped until that changes.
>
> ## Consequences
>
> The gate must sense a Go layer before it can judge the port, so that comes
> first. The sixteen acceptance items of STACK.md become the port's test plan.
> `syn` leaves the tree with Rust, and the index runs on `go/ast`.

## As built — where the port stands

Twenty-two commits on `feat/go-port`, from `6ab6a5f` (stage 0) to `e7488f6`
(CI): the reasoning layer, the gate, the model client, the surfaces that exist,
three dashboard screens, and a Go workflow that runs beside the Rust one.
`go test ./...` is green across thirteen packages and `go vet` is clean.

| Stage | State | Evidence |
|---|---|---|
| 0 the gate learns Go | built | `.facty/ontology.json` names both trees; `crates/facty-gate/tests/go_layer.rs` |
| 1 the model | built | `internal/model`: canonical bytes, eight artifacts; every artifact under `packs/` round-trips |
| 1 packs | built | `internal/pack`: 9 of 9 verify, a changed file refused by name |
| 2 the engine | built | `internal/engine`: purity test, order test; `facty selftest` replays 7 packs |
| 3 the judgment | built | `internal/judgment` + `internal/reasons`: golden render matches the Rust output byte for byte |
| 5 the model client | built | `internal/sense`: cache under both keys, description and coverage prompts hash to the committed pins, the live path tested against a fake provider |
| 6 the gate | built | `internal/gate`: all six corpus cases replay their frozen verdict |
| 7 the surfaces | built, short of the forge | the registry holds twenty-three operations — `adopt`, `gate`, `cases`, `explain`, `inbox`, `answer`, `decline`, the three `interview` operations, the two `senses` operations, `pack_sign`, `pack_verify`, `keys_init`, `keys_list` and seven over the intent tree — and `facty mcp` renders the same table; `selftest` and `hook` sit outside it, by design |
| the question lifecycle | built | `internal/questions`: an unevaluated claim or a richness finding raises a question (`facty gate … --queue <root>` writes it), `facty answer` settles it into a fact that names the person, `facty decline` records why nobody could, and both readers (`facty inbox`, the dashboard's inbox screen) read that one queue |
| mechanical sensing | built | `internal/senses`: `facty senses pmat --repo <dir>` runs the analyzer in the analysed directory and maps its output to facts — confidence 1.0, no clock, repo-relative subjects, a census fact per run so "counted and clean" differs from "never ran", and a rule this build does not know ignored rather than guessed. `facty senses list` says whether the analyzer answered; a missing one is an error, never a clean tree |
| the interview | built | `internal/interview`: the slots of `ost` (eight) and `ontology` (five) as tables, the next question decided by `internal/engine` rather than a scan, the record at `.facty/interviews/<kind>.json`, and three surfaces over one chain — `facty interview` (the feed, JSON), `facty interview answer <slot> <value>`, `facty interview guide`. A tree's answer is refused by name and goes through the operation that owns the edit |
| cold start | built | `internal/ontology/induce.go` reads a checkout: `facty adopt .` on this repository induces `{.agents/**,cmd/**,internal/**,serve/**}` and `**/*_test.go`, which is what the hand-written `.facty/ontology.json` says; a manifest outranks a file count, and a tree with no tests says so instead of guessing. `internal/adopt` writes the document and the report (`facty adopt <checkout>`, a person's operation, not a model's) |
| 8 the dashboard | built | `serve/` on `go.laravel.com`: queue, review card, ontology, inbox, packs, policy, shell, and **the two interview screens** (`/strategy/interview`, `/interview/ontology`) that render the chain's next question and post the answer to the operation that owns it; **the Halogen panel at /admin** with CRUD for goal, opportunity, solution, experiment and evidence over a SQLite projection of `strategy/tree.json` (seeded: 1/23/2/8). An edit form restates statement and status through the tree's own operation and re-projects: a refusal halts the save, and the columns the tree derives (a key, a measure, a bet, a journey) are read-only on the edit page |
| 9 the flip | built | `crates/`, `Cargo.*`, `rust-toolchain.toml`, `.cargo/` and the five cargo workflows are deleted; the ontology, the wrapper and the workflows speak Go |
| CI | built for the tree, not yet for the forge | `.github/workflows/go.yml` runs gofmt, vet, build, test and the binary; the five cargo workflows are gone and no remaining workflow names cargo or rust — `agentic-sdlc`, `comment-handler` and `merge-trigger` are the pipeline's own |

| the spec | built | `internal/spec` + `facty strategy spec <EXP-id>`: the spec a slice
  entails, from the tree and the ontology — the bet, the measurement, where source
  and tests live here, and the list of what nobody has decided yet. Written to
  `strategy/specs/<EXP>.md`, with the path recorded on the node |
| the brief | built | `internal/run` + `facty run <EXP-id> --print-prompt`: the
  lineage above the slice (outcome, problems outermost first, the bet, the stage),
  the spec, and the attempt line with the last failure. Nothing is started |

| the run loop | built | `facty run <EXP-id> --proposer <command>`: a worktree on the
  branch `facty/<EXP-id>` (`.facty/worktrees/run-<EXP-id>`), the brief on the
  proposer's stdin with `FACTY_SLICE` set, the repository's own test command to
  judge the attempt, **then the gate's verdict over the diff** (the worktree's
  changes as a case directory, the index's findings cited; a claim nobody evaluated
  is `unproven`, a pass only when the loop could not have read the description),
  the failure handed back for the next attempt, a deadline per attempt that kills
  the process group (`FACTY_RUN_TIMEOUT`, `FACTY_TEST_TIMEOUT`), and a record at
  `.facty/runs/<EXP-id>.json`. A proposer that hangs fails the attempt instead of
  being counted as one. `--no-gate` judges by the tests alone |

| the pull request | built | `internal/forge` (four reads and two writes behind an
  interface, a GitHub adapter, no merge) and `internal/prgate`: `facty gate-pr
  <owner/repo> <number> --ontology <file> [--comment] [--label]` writes the pull
  request's title, body and diff as a case directory, asks the same gate, and
  posts the comment and the label the caller allowed. Proved against the corpus
  with a fake forge and a test HTTP server; the live GitHub path is unproven here
  (no network) |

| the calibration | built | `facty calibrate-prs <owner/repo> --ontology <file>
  [--limit N] [--out <file>]`: samples the merged pull requests through the same
  forge, judges each, and counts sample, passed, unproven and **false
  rejections** — every pull request in the sample shipped, so a blocked verdict
  is one. Writes `.facty/calibration.json` (with the merged-date range, so a
  sample that reaches back a decade is visible) and nothing back to the forge |

| merging, when a person opts in | built | `.facty/auto-merge.json` (`{enabled,
  by}`) is the licence, and no file means no licence. `facty gate-pr … --merge`
  merges only when the licence is there, the verdict is `ready` and the
  repository's own checks are green — the gate's own check is excluded, because
  it is running while it decides. The merge lives on its own interface
  (`forge.Merger`), which no operation is served from: a surface holding only a
  `Forge` cannot merge by mistake. A refusal is printed, never swallowed |

| adopt with the measurement | built | `facty adopt <checkout> --remote owner/repo`
  also calibrates: `prgate.Calibrate` over the merged pull requests, written to
  `.facty/calibration.json`, and the report says what the gate did on them, with
  the sentence that stops a celebration when there is a false rejection. Without
  `--remote` the report says plainly that no calibration was run |

| the OST reads | built | `facty strategy tree` (`ost_tree`), `facty strategy
  slice <EXP-id>` (`ost_slice`: the chain above the slice, what it measures, the
  spec, the runs and the reviews), `facty strategy experiment-evaluate <EXP-id>`
  (`ost_experiment_evaluate`: met / missed / inconclusive recorded on the node).
  The signal is a closed grammar — `reviews:<verdict>`, `json:<path>#/<pointer>` —
  and a source nobody can read is inconclusive, never missed. `gate-pr` leaves
  the review record the first one reads |

| proposing a slice | built | `internal/propose` (the prompt, the shape check, one
  repair, a miss is unproven rather than a retry) and `internal/slices`: the
  question about a bet, and the tree as the judge of every candidate — each is
  tried on a copy, so a refusal changes nothing and `wrote` is always false.
  `facty strategy propose-slices <SOL-id>` is the operation, `spends: true`, and
  it is the only OST read that does. `strategy.ParseThreshold` is the closed
  `at least 1` / `at most 0` grammar; a proposal must also name the source its
  value is read from |

| the reasoning, in sentences | built | `internal/engine` `Narrative` (the
  derivation graph in causal order, each line carrying the rule's own label,
  reason and premises) and `Diagnose` (per rule, how many facts matched each
  condition); `internal/render` renders them as `Why` and `Diagnose`;
  `facty why <pack-dir> [--phase N --facts <fixture>]` and `facty diagnose
  <pack-dir>` are the two operations. `model.Rule` gained the optional `label`
  and `because` fields the trace reads |

| observing and drift | built | `internal/ontology/observe.go`: `Observe` (what a
  tree shows before any document exists — code, tests, languages, frameworks,
  build markers, written conventions) and `ReportDrift` (code outside every tree
  the document knows, tests it does not place, literals it names that the tree
  no longer holds, top-level directories no pattern names). Operations:
  `facty observe <repo>` and `facty ontology drift`. A fresh induction reports no
  drift against its own tree; the first run of it found two real ones here (the
  `spec` directory rule reading a Go package as a test tree, and three Cargo
  entries left in the document after the Rust tree was deleted) |

What is **not** here yet, in the order it is worth doing:

The twelve-stage path is built end to end: the reasoning system, the gate with
both acceptance contracts, the model client, the index and the rules over it, the
dashboard on Laravel for Go with a Halogen panel whose writes go through the
tree, the hook's four events, keys, signing and verification, the interview and
its twenty-three operations, the question lifecycle, mechanical sensing, CI, the
strict linters and the schema drift test. The Rust tree is gone.

What is left is the factory's own commands, which need a network or a harness to
prove rather than a document to read:

1. **A live forge** — every GitHub path is proved against a test server and a
   fake forge; none of it has been driven against api.github.com from here (no
   network in this sandbox), so the first live run is the one to watch.
