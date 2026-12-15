# Go dependency survey — candidates for a port, none adopted

**Date:** 2026-12-14 · **Status:** candidate survey on branch `spike/go-comparison`;
nothing adopted, no code depends on any of it · **Companions:**
[rust-factory-evaluation-2026.md](rust-factory-evaluation-2026.md) (the ecosystem
comparison), [go-spike-2026-12-14.md](go-spike-2026-12-14.md) (five claims
measured in code)

Rule 8 asks for each dependency's official docs read in full before building on
it, logged in [deps-log.md](deps-log.md). This document is the step before that:
candidate selection, with maintenance evidence, so the full read happens only
for the few modules a port would actually take. Versions and dates below were
checked on 2026-12-14 against GitHub and pkg.go.dev, not against blog posts.

## Where the standard library replaces a crate

Roughly a third of the workspace's dependencies have no Go counterpart to
install, which is the strongest structural result of the survey.

| Need | Rust today | Go | Note |
|---|---|---|---|
| JSON | serde, serde_json | `encoding/json` | v2 shipped stable in Go 1.27; the old API is backed by the new engine |
| Ed25519 | ed25519-dalek | `crypto/ed25519` | the spike verified all nine bundles with it |
| SHA-256, SHA-1 | sha2, sha1 | `crypto/sha256`, `crypto/sha1` | |
| base64, PKCS#8, PEM | base64, pkcs8 | `encoding/base64`, `crypto/x509`, `encoding/pem` | encrypted PKCS#8 needs `youmark/pkcs8`, quiet since 2024 |
| Time | jiff | `time`, `time/tzdata` | loses jiff's span and civil-date convenience |
| Errors | anyhow, thiserror | `fmt.Errorf` with `%w`, `errors.Is`, `As`, `Join` | no stack traces; `cockroachdb/errors` v1.14.0 adds them |
| HTTP client | ureq | `net/http` | retry and backoff are yours |
| Regex | regex | `regexp` | both RE2, so patterns port unchanged |
| Random | getrandom | `crypto/rand` | |
| Subprocesses | process-wrap | `os/exec`, `SysProcAttr{Setpgid}`, `Cmd.WaitDelay` | `CommandContext` kills only the direct child, so the group kill is still yours to write |
| CLI | clap | `cobra` v1.10.2 (45k stars) or `kong` v1.17.0 | kong's struct tags are the closer analogue to clap derive |

Two slots have no good equivalent. `schemars` derives JSON Schema from the types
themselves; the nearest options are `invopop/jsonschema` v0.14.0 (965 stars, no
commit since April) and `google/jsonschema-go` v0.4.4 (young). And `insta` has no
de-facto counterpart: `go-snaps` v0.5.26 sits at 272 stars, nothing else in the
field is larger, and two alternatives have gone quiet. A port would own its
snapshot differ.

## Dashboard and data

| Need | Pick | Version | The caveat |
|---|---|---|---|
| Postgres driver | `jackc/pgx/v5` | v5.13.0 | the default, and what `laravel/go` itself pins; single maintainer |
| Plain `database/sql` | `lib/pq` | v1.12.3 | slowing, no release since April; do not start here |
| Typed queries | `sqlc-dev/sqlc` | v1.31.1 | active commits, but no tag since April and 768 open issues |
| Migrations | `pressly/goose/v3` | v3.30.2 | the 2026 default; `golang-migrate` has the larger base and 512 open issues |
| Web framework | `laravel/go` | v0.3.0 | official sibling of the `laravel-rust` 0.3.0 in use, released the same day; pre-1.0 with 151 open issues |
| Alternative framework | `goravel/framework` | v1.18.1 | stable 1.x and older, but third-party with a smaller community |
| Router | `net/http` ServeMux | Go 1.27 | method and wildcard patterns since 1.22 remove the need for a router; `chi` v5.5.0 if grouping is wanted |
| Templates | `a-h/templ` | v0.3.1118 | typed components, at the cost of a codegen step |
| Logging | `log/slog` | Go 1.27 | stdlib; zap and zerolog are both slower-moving now |
| Tracing | `go.opentelemetry.io/otel` | v1.48.0 | monthly releases, CNCF-backed, and already pinned by `laravel/go` |

What `go.laravel.com` v0.3.0 actually requires, read from its `go.mod` on the
module proxy rather than from a description: `jackc/pgx/v5` v5.12.0 and the
OpenTelemetry trace SDK v1.47.0, plus `go-sql-driver/mysql`, pure-Go SQLite
(`modernc.org/sqlite`, no cgo), `redis/go-redis`, `joho/godotenv`,
`rs/cors`, `golang.org/x/crypto`, and `google/go-cmp` for tests. There is no
logging library and no template engine in that list, so views and logs come from
`html/template` and the standard library behind the framework's own facade.

That means `sqlc`, `goose` and `templ` are additions a project chooses, not parts
of the framework. `sqlc` cannot be a dependency at all, since it is a code
generator; `goose` would duplicate the framework's own migrations; `templ` would
replace its view layer. pgx and OpenTelemetry are the two a facty port would
genuinely inherit.

## git, GitHub, protocols

`go-git` is not usable for this repository as it stands: v5.19.4's own
compatibility table marks `git-worktree` unsupported, and v6 offers worktree
operations only through an experimental `x/plumbing/worktree` package without
lock, move or prune. Since facty commits on branches in linked worktrees,
shelling out to `git` stays the answer, which is what the Rust code already does.

| Need | Pick | Version | The caveat |
|---|---|---|---|
| GitHub API | `google/go-github/v93` | v93.0.0 | v89 to v93 shipped in four months, each a new import path |
| MCP server | `modelcontextprotocol/go-sdk/mcp` | v1.9.1 | official; generic `AddTool` infers schemas and validates arguments |
| JSON-RPC | stdlib `bufio` plus `encoding/json` | — | about fifty lines for MCP's newline framing; `creachadair/jrpc2` if wanted |
| YAML | `go.yaml.in/yaml/v4` | v4.0.0 | `gopkg.in/yaml.v3` is frozen with 42k importers; v4 is the maintained line |
| TOML | `pelletier/go-toml/v2` | v2.4.3 | comment-preserving edits landed in July |

## The reasoning layer, where the walls are

| Candidate | Version | Verdict |
|---|---|---|
| `codeberg.org/TauCeti/mangle-go` | v0.7.0 | Datalog with aggregation and function calls, pre-1.0, one maintainer, moved off GitHub so `github.com/google/mangle` is frozen at v0.4.0 |
| `duynguyendang/manglekit` | v0.13.1 | nine stars, one author; a reference implementation, not a dependency |
| `open-policy-agent/opa` | v1.23.2 | healthy and embeddable, but its signed bundles compete with the trust model in ADR-0006 |
| `cel.dev/cel-go` | v0.33.4 | healthy; the module moved off `github.com/google/cel-go` |
| `hyperjumptech/grule-rule-engine` | v1.20.4 | Rete engine with nothing merged for about a year |
| `bilibili/gengine` | v1.5.7 | abandoned since 2021 |
| `ichiban/prolog` | v1.2.2 | stale since October 2024; `trealla-prolog/go` v0.25.0 is the maintained option |
| OR-Tools CP-SAT for Go | pseudo-version | in-tree since 2024, reworked 2026-12-14, but cgo, untagged and zero importers |
| Z3 for Go | pseudo-version | maintained upstream, cgo, no tagged module |
| `gonum/optimize` | v0.17.0 | not a linear-programming solver, despite the name |
| native MILP | none | no in-language option |
| `LadybugDB/go-ladybug` | v0.17.0 | official but cgo, 26 stars, behind core; not needed, the graph view was retired |
| `kuzudb/go-kuzu` | archived | the parent project was archived in October 2025 |
| `duckdb/duckdb-go/v2` | v2.20001.0 | healthy, cgo, SQL rather than Cypher |

## One wall, and it is cgo

The deployment argument for Go is real for a pure-Go dependency set: one command
per target, static binaries, no musl toolchain. It survives everything in this
survey except constraint solving, where every credible option is cgo or a
subprocess: CP-SAT's Go bindings are untagged and unused, Z3's are cgo, and no
native MILP solver exists.

An earlier draft of this document called the graph store a second wall. It is
not. No crate in the workspace references `lbug`, `kuzu` or `duckdb`, and
`facty-engine` holds facts in per-run in-memory indexes with no query engine and
no resident state. ADR-0019 and rule 12 of `AGENTS.md` still describe an embedded
graph view and are stale on the point, so the LadybugDB rows above are recorded
for completeness rather than because a port would need them.

## Corrections to the factory evaluation

Five claims in [rust-factory-evaluation-2026.md](rust-factory-evaluation-2026.md)
no longer hold as written, all of them checkable against the versions above:

1. OR-Tools no longer answers "not planned": CP-SAT Go bindings landed in-tree in
   2024 and were reworked on 2026-12-14. They are cgo, untagged and unused, so
   the conclusion survives while the reason changes.
2. `gonum/optimize` is not a linear-programming solver. Its own docs say it
   minimises nonlinear functions, so "fall back to gonum" would be a mistake.
3. `laravel/go` now exists as an official sibling, released in step with the
   `laravel-rust` in use. The full-stack row of the comparison predates it.
4. Mangle moved to Codeberg. The GitHub path in the evaluation resolves to a
   frozen v0.4.0 and fails Go's module path check without a `replace`.
5. `cel-go` moved to `cel.dev/cel-go`; the GitHub import path is a read-only
   shim scheduled for removal.

## Bus factor

Most of the recommended set is one person deep: pgx, templ, sqlc's release
cadence, kong, pelletier's TOML, `creachadair/jrpc2`, and go-github's release
manager. That is not a reason to refuse the ecosystem, and the Rust side has the
same shape in places. It does argue for pinning exact versions and vendoring the
symbolic modules, since a stalled maintainer there fails silently rather than
loudly.

## Next step, if a port is ever seriously considered

Read the full docs for the handful of modules a port would actually take, in the
form rule 8 requires, and log them here rather than in this survey. The two
questions worth answering first are whether cgo is acceptable at all, and
whether the engine is facty's own or Mangle's, because those two decide every
row above them.
