# ADR-0023 — The web app is Laravel Rust serving server-rendered templates

**Date:** 2026-12-11
**Status:** accepted (PO direction, 2026-12-11)
**Supersedes:** [ADR-0022](0022-web-app-one-react-spa.md) on the stack.
ADR-0011's hard constraints carry over unchanged: baked assets, gateway-served,
no logic in the UI, one op set, permissive licenses, no vendor SDKs.
**Related:** [ADR-0020](0020-ops-registry-product-contract-dashboard-factory-window.md)
(the ops registry is the contract, and it is what makes this decision
reversible), [ADR-0021](0021-orchestration-schema-postgres.md) (the
orchestration schema the gateway now has a migration tool for),
[PRD-008](../prd/PRD-008-opportunity-solution-tree.md) (the surface this
stack serves), deps-log entry 2026-12-11.

## Context

ADR-0022 settled on one React SPA and retired the Svelte prototype. Two
things have changed since.

The Python implementation was deleted on 2026-12-10
(`b4a62dc`, "the Rust workspace is the only implementation"). The gateway
the SPA talked to went with it. There is no HTTP server anywhere in the
Rust workspace; `ureq` is a client. `serve` and `init-db` both print that
they live in `./facty-legacy`, a directory that does not exist. Every
screen on the `feat/react-floor-scaffold` branch therefore renders a
placeholder, and its Playwright config cannot start.

PO direction (2026-12-11): model the OST inside Facty and build the SDLC
dashboard on it; prefer a framework over a bespoke server; comfortable
with TypeScript where it is needed; follow Laravel conventions; world-class
UX is a standing requirement; no elaborate frontend features yet.

How much UX a framework can carry depends on the surface. ADR-0020 states
the dashboard is read-mostly by design, because agents write through ops.
A read-mostly surface of tables, trees and verdict cards is where
client-side rendering earns least.

## The survey

Full-stack Rust frameworks with a serious steward, checked against
crates.io and their own docs on 2026-12-11 (versions and read list in the
deps-log):

| Framework | Version | First release | Downloads | Steward | Frontend story | Self-described maturity |
|---|---|---|---|---|---|---|
| `laravel-rust` | 0.3.0 | 2026-11-29 | 186k | Laravel / Taylor Otwell | Inertia (React, Vue, Svelte) + MiniJinja templates | first beta |
| `topcoat` | 0.12.1 | 2026-04-17 | 186k | `tokio-rs` / Carl Lerche | Rust `#[page]` + `view!` macros | "early-stage and experimental, expect breaking changes" |
| `loco-rs` | 1.4.0 | 2023-11-23 | 842k | community | Tera templates, generators, SeaORM | 1.x |
| `cot` | 0.8.0 | 2018-05-28 | 28k | small | templates | not a contender |

Topcoat is the technically closest answer to "share code and avoid
JavaScript": Rust views, one language, an admin demo in the repo. It is
also the one that labels itself experimental, and its `view!` language is
new to every model and every person who would work on this. Loco is the
only 1.x, with three years behind it, and the lowest risk of the three.
Laravel Rust is twelve days old with the most conventional API surface.

## Decision

**The gateway is a new `facty-serve` crate built on `laravel-rust`,
pinned to an exact 0.3.x, serving server-rendered MiniJinja pages.**

- Pages are `.html` templates under `resources/views`, rendered by the
  framework's `view` and `data!` macros. No WASM, and no second
  application to build.
- **Node is a build-time toolchain and nothing more.** The framework's own
  installation guide requires Node and Git beside Rust, and its skeleton
  builds styles and scripts through Vite into `public/build/`
  ([installation](https://laravel.com/rust/docs),
  [structure](https://github.com/laravel/rust-framework/blob/main/docs/structure.md)).
  ADR-0011 already allows build-time egress on the host, so Vite runs in
  the image builder. The runtime image ships no node.
- **Inertia is available and not used.** It stays the escape hatch for a
  screen that genuinely needs a SPA; choosing templates now does not burn
  that bridge. The framework's view docs name server-rendered HTML and
  HTMX as supported uses for views, so this is a supported path rather
  than a deviation.
- TypeScript, where it is used at all, lives in `resources/js/` and covers
  progressive enhancement only: the live feed, and any interaction a
  server round-trip cannot carry. It is not a second application.
- The framework's own pieces replace work ADR-0021 and task 006 planned to
  hand-roll: migrations for Postgres, `queue` for dispatch, `workflow` for
  durable multi-step runs that survive a restart, `broadcast` for the live
  feed, `auth` and authorization for the tier ADR-0020 deferred, and
  parallel HTTP tests for the parity rule.
- `facty-model` and `facty-engine` never depend on it. Framework types do
  not cross into the artifact model, and `purity.rs` keeps its guarantees.
- **There is one dashboard.** The Svelte prototype was deleted from the
  tree on 2026-12-11 (`web/`, 154 tracked files) rather than parked, and
  the React scaffold branch is superseded. A prototype left in place
  invites a later session to extend the wrong surface, so anything that
  describes itself as "a" dashboard is confusion waiting to happen.

## Why this is the safe call despite 0.3.0

A twelve-day-old dependency would normally be disqualifying. Here the
choice is contained by a decision already made: ADR-0020 made the ops
registry the versioned product contract, and every client speaks it. The
framework is therefore an implementation detail behind `/api/ops`. If it
churns badly enough, it is replaced and the CLI, the MCP server and the
page templates do not notice. That containment is the reason this ADR can
accept the risk rather than the reason to avoid the framework.

The remaining risk is API drift between minor versions, priced as: pin
exactly, never chase, and keep the surface in one crate.

## Conventions we follow

The point of following the skeleton's layout is that a version bump moves
the skeleton, not our code. Everything below comes from the framework's
own [directory structure](https://github.com/laravel/rust-framework/blob/main/docs/structure.md)
and [views](https://laravel.com/rust/docs/views) guides, read 2026-12-11.
Where a rule exists, we follow it; the deviations are listed separately.

### The workspace layout

One workspace at the repository root: `Cargo.toml`, `Cargo.lock` and
`rust-toolchain.toml` at the top, every crate under `crates/`, and a single
`target/` shared by all of them. `crates/facty-serve` is the dashboard
application: a workspace member, but not a default member, because its tests
need Postgres and a bare `cargo test` should not.

The dashboard is started from its own directory rather than from the root. The
framework's `APP_BASE_PATH` defaults to `.` and resolves `.env`, `resources/`
and `database/` from there, which its own docs describe as the setting for
"when the application doesn't start from its root directory, such as under a
process manager".

Two conventions pull against each other and this layout is the compromise.
Rust monorepos put the workspace at the root and name directories for their
role; Laravel Rust applications expect to be an application root, with
`resources/`, `database/`, `public/` and `.env` beside the manifest. Putting
the app at `crates/facty-serve` satisfies both, and keeps one build cache
instead of two.

### Where each thing goes

| Framework convention | What it is | Facty's use |
|---|---|---|
| `src/routes/api.rs` | stateless routes, automatically prefixed `/api` | the ops registry: `/api/ops`, `/api/cases` |
| `src/routes/web.rs` | sessions, encrypted cookies, CSRF | the dashboard pages |
| `src/http/handlers/` | one module per resource | `handlers::ops`, `handlers::strategy` |
| `src/models/` | database models | Postgres orchestration state (ADR-0021) |
| `src/workflows/` | durable workflows | the run state machine |
| `src/config/` | typed config sections | deployment configuration |
| `src/app.rs` | `configure`: migrations, providers, auth guard, route files, middleware | the one registration point |
| `src/main.rs` | serves, or runs a named console command | `facty serve` |
| `src/testing.rs` | same `configure`, plus `for_testing` and `refresh_database` | parity tests |
| `resources/views/` | `.html` views | every page |
| `resources/js/` | frontend source, built by Vite | the live feed only |
| `database/migrations/` | migrations | the ADR-0021 schema |

The `api.rs` prefix is the happy accident that makes this fit: a stateless
route file that is already namespaced under `/api` is exactly the shape
ADR-0020's registry wanted.

### Rules

1. **Keep `[lib]` named `app`.** The framework and the test harness import
   application code through that name. Rename the `[package]`, never the
   library.
2. **Declare every module in `src/lib.rs`.** Rust compiles only declared
   modules, and a missing `mod` line fails silently: the file is skipped
   and nothing in it runs. This is the one convention that produces no
   error, so it belongs in review checklists.
3. **Register by attribute, not in `app.rs`.** Commands, schedule entries,
   listeners, jobs, services, feature flags and config sections are found
   by their attributes in any declared module. `app.rs` is for migrations,
   service providers, the auth guard, route files and middleware.
4. **Prefer feature modules to kind directories** for anything cohesive. A
   `src/gate/` module may hold its handlers, config section and queued jobs
   together; `src/services/` is for standalone clients.
5. **Give each multi-handler view a `#[derive(Serialize)]` struct**, so the
   compiler checks that every handler supplies every field the template
   reads.
6. **Postgres goes in as a Cargo feature**, not a default in the workspace
   root, matching the framework's `database-postgres` feature.
7. **Declare `rust-version = "1.99"`** in `facty-serve/Cargo.toml`. The
   framework requires 1.99 or later; the workspace currently declares none.

### Where we deviate

Three, all in the page layer, and each chosen so a bump cannot surprise us.

1. **Pages are views, not Inertia.** The scaffold ships Inertia + React +
   TypeScript. We render `.html` views instead, which the views guide
   documents as supported for server-rendered HTML. Nothing we write
   depends on the Inertia contract, so a change there reaches us only if
   we later adopt it.
2. **`resources/js/` holds one enhancement, not page components.** The
   scaffold's `app.tsx` and `pages/` are removed, and the directory keeps
   the live-feed script.
3. **No SSR bundle.** `bootstrap/ssr/` is never built, because there is no
   client-side page tree to render on the server.

The cost of deviating is that `laravel new` regenerates what we removed.
That is a one-time diff per scaffold refresh, not a pattern to maintain.

### Workflow rules

Workflow code is replayed, so it carries rules the rest of the crate does
not. These come from [workflows.md](https://github.com/laravel/rust-framework/blob/main/docs/workflows.md)
and are enforced by the framework, which fails the run and names the last
step it passed:

1. **All I/O inside steps.** Awaiting anything other than an operation on
   `&Run` fails the run, because a query or a call may answer differently
   on replay.
2. **Branch only on inputs and recorded results.** Read the clock and
   random values inside steps. `run.id()` and `run.started_at()` replay
   deterministically and are safe anywhere.
3. **Step names and wait tokens are unique within a run.** A repeat fails
   the run.
4. **No `task::select!` or spawned tasks around steps.** A cancelled branch
   stops mid-step and restarts on the next advance. Chain `.timeout(..)`
   on `wait_for` instead.

Changing a workflow while runs are in flight follows the framework's
matrix, and this is the table to consult before any bump:

| Change | Effect on in-flight runs |
|---|---|
| Add a step | runs the new step once reached |
| Remove a step | ignores the recorded result |
| Rename a step | executes again under the new name; avoid where it has side effects |
| Change a step's output type | fails the run unless the stored JSON still deserialises; use `#[serde(default)]` and `#[serde(alias)]` |
| Rewrite the flow | new workflow struct, old one retained until runs finish |

## Upgrading

The framework treats upgrades as an agent task, which suits this repo.
Every published release ships version-matched documentation inside the
crate, plus a release-by-release breaking-change log at `docs/upgrade.md`
that is applied oldest to newest
([upgrading](https://github.com/laravel/rust-framework/blob/main/docs/upgrading.md)).

The procedure for a bump:

1. Read the `docs/upgrade.md` sections between our version and the target.
2. Pin the new patch exactly. Never widen the range.
3. Run the framework's `upgrading-laravel-rust` agent skill, which bumps
   the crate, migrates the code, and verifies Clippy and the test suite.
4. Confirm `facty-engine`'s `purity.rs` still passes, which it will unless
   something leaked across the crate boundary.

The skill is not in the repo yet because `facty-serve` does not exist. When
the crate lands, its install step is the framework's one-paste prompt, into
`.agents/skills/upgrading-laravel-rust/SKILL.md` and listed under the
Skills section of `AGENTS.md`. After that, an upgrade is a request to run
the skill.

Declaring the upgrade path here is what makes the 0.3.0 risk acceptable:
the failure mode is a documented migration, not an archaeology exercise.

## On sharing code

The PO's wish was to share code and avoid JavaScript. Templates deliver
the second completely and the first partly, and the boundary is worth
stating plainly so nobody expects more.

| What is shared | How | Status |
|---|---|---|
| The artifact model | pages are rendered from `facty-model` structs through serde | now |
| The JSON Schema | `facty-model` already depends on `schemars`; emit schema, validate inputs | now |
| Compiled types in the browser | would need WASM (Leptos, Topcoat) | not taken |

The drift that motivated the wish is real and does not need WASM to fix.
The React scaffold hand-writes `BundleEntry` and `CaseEntry` interfaces
that transcribe Rust structs. Templates remove that transcription, because
the page is rendered from the struct itself.

The framework's views guide goes further and settles the question: pass a
`#[derive(Serialize)]` struct to `view`, and **"the compiler verifies that
every handler supplies all required fields"**
([views](https://laravel.com/rust/docs/views)). The rule that follows is
to give every view that more than one handler renders its own struct, so a
renamed or dropped field is a compile error rather than a blank cell. That
is the askama benefit without a second engine, and it replaces the render
test as the primary guard.

Two behaviours make the remaining seam loud rather than silent: a missing
view file returns 500, and so does a template referencing a variable that
was not passed. In debug mode the error page points at the template's file
and line.

## MCP and the dashboard

Three surfaces, one registry. `crates/facty-cli/src/ops.rs` already declares
every operation once — name, CLI path, params, an `mcp` flag, and the
function that runs it — and `facty mcp` builds `tools/list` from that
table. The rule the table encodes points one way: an operation marked
`mcp` must also be reachable on the CLI, and the reverse is deliberately
false "because merging a pull request is something a model must not be
able to call."

The gateway adds two things, and neither is a fourth API:

1. `/api/ops` renders the same table, which is ADR-0020's contract.
2. **MCP over Streamable HTTP** at one endpoint, dispatching to the same
   runners, for agents that cannot spawn a local stdio process. `facty
   mcp` on stdio stays for harnesses that can.

So the dashboard relates to MCP in two ways, and only the second is new:

- **It displays the MCP surface.** Which tools are exposed, which agents
  are connected, what they called. That is OPP-2's "what is running" view
  with a concrete source rather than a guess.
- **It is where the human-only operations live.** All four operations in
  the registry today are `mcp: true`, and there are no `mcp: false` ones,
  because there has been no human surface to put them on: merging is
  still a CLI flag (`gate-pr --merge`). The dashboard is what turns
  merge, override and certify into real operations marked `mcp: false` —
  reachable from the dashboard and the CLI, never from a model.

That gives the division in one sentence: **MCP is the agent surface, the
dashboard is the human surface, both call the same registry, and the
difference between them is authorisation rather than behaviour.**

### On the community MCP crates

Three exist as of 2026-12-11: `laravel-rust-mcp` 0.1.3 (23 downloads),
`laravel-mcp-server` 0.2.0 (15) and `laravel-mcp` 0.4.0 (166), all first
published between 2 and 5 December 2026 under near-identical names. Not
adopted. Facty's MCP server is already registry-driven and small enough to
read in one sitting, so a port would duplicate it for no functional gain,
and a crate days old with a name one character away from its siblings is a
supply-chain risk rather than a dependency.

One consequence to plan for: the MCP dispatcher currently lives inside
`facty-cli`. Serving it over HTTP from the gateway means reaching it from a
second binary, so it moves to a shared module or a small crate. That is a
refactor to schedule with the crate, not a decision to record.

## Considered options

- **Topcoat.** Rejected for now. The strongest technical fit and the best
  answer to the sharing wish, but it asks the project to adopt a novel
  view language and an explicit "expect breaking changes" posture at the
  same time, on the surface where the PO wants world-class UX. Revisit if
  Laravel Rust disappoints.
- **Loco.** The lowest-risk option and a legitimate fallback. Rejected
  because its frontend and convention story is thinner than the PO's
  stated preference for Laravel conventions, and because Laravel Rust
  ships the orchestration primitives this product actually needs.
- **Plain axum plus sqlx and askama.** Rejected. It is the bespoke option
  the PO ruled out, and durable step semantics are the kind of thing that
  looks like a weekend and is not.
- **Keep React and add a gateway under it.** Rejected on the PO's
  direction to avoid JavaScript where a server can do the work, and
  because it keeps a node toolchain in the image for no gain on a
  read-mostly surface.
- **Leptos or Dioxus for true type sharing.** Rejected for now. It buys
  browser-side compiled types at the cost of a WASM toolchain and the
  least agent-covered UI surface available, which matters because the
  factory builds its own UI with agents.

## Consequences

- The runtime image keeps no node and no npm at run time. Assets are
  compiled by Vite in the image builder into `public/build/`, which is
  exactly the shape ADR-0011 already required: every byte baked at build
  time, served by the gateway, no runtime egress.
- The `web/` prototype is gone, and the `feat/react-floor-scaffold` branch
  is superseded. What survives from both is written down rather than
  checked out: the route structure, the plain-language naming, the honest
  empty states, and the J1/J2 journey specs. Those port as requirements,
  not as code.
- The graph and tree screens lose React Flow and TanStack Table. Both
  become server-rendered SVG or nested HTML with a small amount of
  enhancement. This is acceptable for a tree of tens of nodes and is a
  real constraint if the tree grows to thousands.
- Playwright stays the top of the test pyramid and is framework-agnostic,
  so the journey suite survives the stack change.
- Live updates still need some client-side JavaScript. This ADR does not
  pretend otherwise; it confines that JavaScript to one concern.
- Anyone reading the code needs to know Rust and Jinja rather than React.
  For this project that is a smaller set of skills than it sounds, and it
  is the set already required for the engine.

## Validation

How we will know this was the right call.

| Signal | Target | Measurement |
|---|---|---|
| The gateway serves real artifact state | J1 and J2 journeys pass headless against it | Playwright, `web/e2e/` |
| Template drift is caught | a renamed field fails the build, not a page | a view struct per multi-handler view |
| Upgrade cost is bounded | a minor bump needs no change outside `facty-serve` | diff shape of each bump against `docs/upgrade.md` |
| The engine is untouched | `purity.rs` green throughout | `cargo test --workspace` |
| UX is not compromised | every screen readable by someone who has not seen Facty | cold-read walkthrough per screen |

Revisit if Laravel Rust makes a breaking change that cannot be absorbed
in `facty-serve` alone, or if a screen cannot reach world-class UX without
an SPA. In the second case Inertia is already in the framework.

## References

Primary sources read for this decision on 2026-12-11, with the full list
and the versions in [docs/research/deps-log.md](../research/deps-log.md):

- [Laravel for Rust — installation](https://laravel.com/rust/docs): toolchain (Rust 1.99+, Node, Git), the `laravel` CLI, the scaffold's default Inertia + React + TypeScript + Tailwind + Vite, `[lib]` named `app`, PostgreSQL default.
- [Directory structure](https://github.com/laravel/rust-framework/blob/main/docs/structure.md): the root layout, `src/app.rs`, `src/main.rs`, `src/testing.rs`, route files and their `/api` prefix, attribute-based registration, the undeclared-module failure mode.
- [Views](https://laravel.com/rust/docs/views): `.html` under `resources/views`, `view` and `data!`, dot notation, `route.view`, `render`, the 500 on a missing view or variable, and the `Serialize`-struct convention that makes fields compile-checked.
- [Templates](https://laravel.com/rust/docs/templates): Jinja syntax and filters, `app_name` and `app_url`, layouts, includes, macro components, Vite assets.
- [Workflows](https://github.com/laravel/rust-framework/blob/main/docs/workflows.md): replay from the top on every advance, the four rules for `handle`, and the in-flight change matrix.
- [Upgrading](https://github.com/laravel/rust-framework/blob/main/docs/upgrading.md) and [upgrade guide](https://github.com/laravel/rust-framework/blob/main/docs/upgrade.md): the agent-skill procedure and the release-by-release breaking-change log.
- [crates.io `laravel-rust`](https://crates.io/crates/laravel-rust): 0.3.0, first published 2026-11-29, nine releases in twelve days.
