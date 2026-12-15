# facty-serve

The dashboard. One web app, served by the Rust binary, reading artifacts the
engine already committed ([ADR-0023](../docs/adr/0023-web-stack-laravel-rust-templates.md)).

It is a Laravel Rust application laid out the way the framework's own skeleton
lays one out, so a `laravel-rust` bump moves the skeleton rather than this code.
The skills under `../../.agents/skills/` are the conventions it follows.

## What it does today

The dashboard reads artifacts the engine committed and writes only through the
same model methods the CLI uses, so a browser and a terminal cannot disagree
about whether an edit is allowed.

The front door is the queue, not the catalog. A catalog answers "what exists",
which nobody arrives with; the queue answers "what is waiting on me". The
reasoning behind the screens, and the projects they were read against, is
[the UI review](../../docs/research/ui-ux-review-2026-12-12.md); the visual
grammar lives in one hand-written file, `public/app.css`.

| Route | What it answers |
|---|---|
| `GET /` | what needs a person now: verdicts the gate would not settle alone, slices whose attempt stopped, and slices no pull request has claimed |
| `GET /bundles` | every signed bundle on disk: version, kind, signing key, evidence count, and whether the signature verifies |
| `GET /strategy/map` | the tree as a picture: outcome, problems, bets and slices, drawn from a nested list with no JavaScript |
| `GET /strategy/brief` | the same tree read-only: forms and model drafts hidden, for sending on |
| `GET /strategy` | the intent tree: the outcome, the problems, the bets, the slices, the product's rung, and what is wrong with the tree |
| `GET /strategy/slices/{id}` | one slice: its spec, runs, reviews, the reading of its pass signal, its stage and half of the loop, and one next step |
| `GET /reviews` | every judged pull request, split by whether a person has to act, and what the gate keeps refusing, counted across them |
| `GET /reviews/{key}/{number}` | one verdict: the claims, the evidence that retired them, the remedy |
| `POST /strategy/{goal,problems,bets,slices,evidence,evaluate}` | the edits, through `StrategyStore::edit` |
| `POST /strategy/slices/{id}/{spec,run,stage,turn}` | derive the spec, start a run, move the rung, turn the loop |
| `GET /api/…` | the same data as JSON: `needs`, `bundles`, `strategy`, `strategy/slices/{id}`, `strategy/problems/{id}`, `reviews` |
| `GET /up` | health check |

A bundle that fails verification is listed as **unverified with the reason**,
never as signed. That rule is the same one the gate applies to a pull request
it could not sense.

## The schema

The dashboard owns the relational schema; `facty-model` owns the shape
([ADR-0025](../../docs/adr/0025-dashboard-owns-the-relational-schema.md)). Tables,
one migration each, all projections of an artifact:

| Table | Projection of |
|---|---|
| `strategy_goals`, `strategy_opportunities`, `strategy_solutions`, `strategy_experiments`, `strategy_evidence` | `strategy/tree.json` |
| `judgement_runs`, `judgement_frames` | `.facty/reviews/<repo>/<n>/record.json` |
| `ontologies` | the signed ontology pack under `bundles/` |

Three things keep it honest, and each is a test rather than a promise:
`tests/schema.rs` fails when an artifact grows a field with no column;
`tests/projection.rs` proves a synced tree reads back as the tree; and the
ontology row exists only for a pack whose signature verified.

Trees carry their whole ancestry as an `ltree` path (`goal_1.opp_2.sol_1.exp_1`)
with a GiST index on the cast, and a frame's slots are an `hstore` with a GIN
index — the two reasons a subtree query or a claim census is one statement
rather than a walk.

```bash
cargo xtask serve migrate   # create or update the tables
cargo xtask serve sync      # project the tree and the review records
cargo xtask serve embed     # read the corpus, then embed what has no vector yet
cargo xtask serve seed      # the demo user, and the ontology from its signed pack
```

`serve embed` is the one command here that can spend money: an embedding is a model
call, so it is pinned in `.facty/claims` beside the gate's claims and written to
`llm-calls.jsonl`. Without `FACTY_SENSE=live` it reports which work products have no
vector instead of paying for them, which is ADR-0033 §5 — a gap a page can show, never
a vector filled silently inside a build.

The retrieval tables need the **`vector`** extension (pgvector). The migration creates
it, so the database user must be allowed to; on this machine pgvector was built from
source for `postgresql@17` because the Homebrew bottle targets 18 and 19. The commands
and the reasoning are in [docs/research/deps-log.md](../../docs/research/deps-log.md).

## Running it

Postgres is required: the web route group uses the database session driver.
This machine has `postgresql@17` from Homebrew; the cluster lives at
`/opt/homebrew/var/postgresql@17` and the superuser is the OS user, so the
database URL is `postgres://chart@127.0.0.1:5432/facty`.

From the repository root (this crate must be started from its own directory —
the framework resolves `.env`, `resources/` and `database/` from the working
directory, which the `serve` tasks do for you):

```bash
cargo xtask serve db        # start postgres if it is not already up
cargo xtask serve migrate   # create the tables (once, and after new migrations)
cargo xtask serve run       # http://127.0.0.1:8000
cargo xtask serve test      # this crate's tests
cargo xtask serve stop      # stop a running dashboard
```

Those tasks live in `crates/xtask`; `cargo xtask --help` is the reference.

Or by hand, from this directory:

```bash
pg_ctl -D /opt/homebrew/var/postgresql@17 start   # if not running
createdb -h 127.0.0.1 -U chart facty              # if the database is missing
cargo run -- key:generate --force                 # once; writes APP_KEY to .env
cargo run -- migrate
cargo run
```

`.env` is gitignored and holds `APP_KEY`: never commit it. `key:generate`
refuses to overwrite an existing key without `--force`, because replacing it
makes existing encrypted data unreadable unless the old key is listed in
`APP_PREVIOUS_KEYS`.

The Laravel CLI (`laravel` 0.5.3, from `laravel.com/install.sh`) is installed at
`~/.laravel/bin`, and newer than the framework it drives. Nothing here depends
on it yet: `laravel dev` runs the server, queue worker and Vite together, and we
have no queue worker and no frontend build. Use `cargo run` until there is.

## Testing

```bash
cargo test
```

Tests use `#[laravel::test]` and the framework's in-process client, so they
exercise the real routing, middleware and handler stack without binding a port.
`refresh_database` gives each test its own database. See
[the testing guide](https://github.com/laravel/rust-framework/blob/main/docs/testing.md).

## Where things go

The layout is the framework's, not ours:

| Path | Holds |
|---|---|
| `src/app.rs` | `configure`: migrations, providers, auth guard, route files, middleware |
| `src/routes/web.rs` | pages |
| `src/routes/api.rs` | JSON routes, automatically prefixed `/api` |
| `src/http/handlers/` | one module per resource |
| `src/catalog.rs` | reading the artifacts — a feature module, not a handler |
| `resources/views/` | `.html` templates, Jinja syntax via MiniJinja |
| `public/` | static assets |

Declare every module in `src/lib.rs`: Rust compiles only what is declared, and a
missing `mod` line fails silently.

## Deviations from the skeleton

Three, all in the page layer, recorded in ADR-0023:

1. **Views, not Inertia.** The skeleton's React/TypeScript pages are removed.
2. **`resources/js/` is gone.** It returns for the live feed, and for nothing else.
3. **No Vite yet.** `public/app.css` is hand-written. Tailwind and Vite come back
   when a screen needs them; the templates guide covers Vite assets.

The `redis` and `sqs` Cargo features are also off until something needs them,
which keeps the build short.
