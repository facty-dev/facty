# facty-serve

The dashboard. One web app, served by the Rust binary, reading artifacts the
engine already committed ([ADR-0023](../docs/adr/0023-web-stack-laravel-rust-templates.md)).

It is a Laravel Rust application laid out the way the framework's own skeleton
lays one out, so a `laravel-rust` bump moves the skeleton rather than this code.
The skills under `../../.agents/skills/` are the conventions it follows.

## What it does today

One screen and two JSON routes, all read-only:

| Route | What it answers |
|---|---|
| `GET /` | every signed bundle on disk: version, kind, signing key, evidence count, and whether the signature verifies |
| `GET /api/bundles` | the same rows as JSON |
| `GET /api/version` | the framework version |
| `GET /up` | health check |

A bundle that fails verification is listed as **unverified with the reason**,
never as signed. That rule is the same one the gate applies to a pull request
it could not sense, and it is what makes the dashboard worth trusting: it
reports what it can prove and nothing else.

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
