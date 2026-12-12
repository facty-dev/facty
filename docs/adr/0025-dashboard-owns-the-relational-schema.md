# ADR-0025: The dashboard owns the relational schema; the model owns the shape

**Status:** accepted (2026-12-12).

## Context

ADR-0021 fixed the storage boundary — anything that must replay with the verdict
is an artifact in git, anything supervisory is Postgres — and deferred the
schema. The dashboard (ADR-0023) then arrived with a Postgres connection and no
tables of its own: the default `users`, `sessions`, `cache` and `jobs`, and
nothing about the domain.

Meanwhile the intent tree is a file (`strategy/tree.json`) and review records are
files (`.facty/reviews/`). Reading a file is the right way to show one artifact.
It is the wrong way to answer a question that spans many: which slices are
unproven, which pull request is evidence for which slice, which claim the gate
refuses most often, and what sits under one problem. Those are joins and
aggregates over accumulated history, which is the workload a relational schema
exists for.

The risk in adding one is drift: a second place that describes the domain, and a
field added to `facty-model` that the database never learns about.

## The decision

**`facty-model` owns the shape. The dashboard owns the schema. A test holds the
two together.**

1. **One table per node type.** `strategy_goals`, `strategy_opportunities`,
   `strategy_solutions`, `strategy_experiments`, plus `strategy_evidence` for the
   evidence list every node type carries. Each column is a field of the artifact.
   Nested artifacts are flattened rather than stored as documents: a slice's
   `passSignal` is `measure`, `threshold_kind`, `threshold_number`,
   `threshold_text` and `signal_source`, and its `outcome` is four more columns.
   A screen filters on what a signal measures without opening a JSON document.

2. **The drift test is the integration.** `crates/facty-serve/tests/schema.rs`
   reads each artifact's JSON Schema (which `facty-model` already derives) and
   asserts every serialised field has a column in the table that holds it, or is
   named explicitly as projected somewhere else — `parent` is `parent_id`,
   `evidence` is the evidence table. A field added to an artifact without a
   migration fails the test with the column it needs.

3. **Trees are ltree paths that span the whole vertical slice.** Every node
   carries `path`: `goal_1.opp_2.sol_1.exp_1` for a slice, `goal_1.opp_2` for the
   problem it sits under. Each node table indexes `((path::ltree))` with GiST, so
   "everything under this problem" is one `<@` that returns the nested problems,
   the bets that answer them and the slices those bets test — in tree order, one
   round trip. The column stays `text` so a model read decodes it without knowing
   the extension; the index is on the cast, which is the same value.

4. **Semi-structured slots are hstore.** A judgement frame carries its slots in
   `judgement_frames.slots`, an `hstore` with a GIN index: `claim` and `observed`
   today, and a new slot name tomorrow costs a bind rather than a migration. A
   flat map of names to strings is what a frame's slots are, so a `jsonb`
   document would pay a parse per row for the same data, and a `frame_slots`
   table would give an entity that nothing references. The census an ontology
   needs (`each(slots)`, grouped) is one query.

5. **A projection is derived, replaced wholesale, and refreshed explicitly.**
   `facty:sync` (or `cargo xtask serve sync`) deletes and rewrites the projection
   inside one transaction. Nothing writes a projection row by hand. A page that
   would read a stale projection says so instead of showing a confident zero.

6. **Where a model cannot express the shape, say so.** `laravel-rust` 0.3.0 has
   no model field type for an hstore, so `judgement_frames` has no model: it is
   read through `db::FromRow` with an explicit column list
   (`services/judgement.rs`). This is recorded in the model module's doc comment,
   because an absent model otherwise reads as an oversight.

## Consequences

- Adding a field to an artifact is a two-file change: the model and a migration.
  The test refuses to let it be one.
- The dashboard answers cross-cutting questions from Postgres and still renders
  each artifact from the file it lives in. Neither surface contradicts the other,
  because the projection is replaced from the artifact, never the reverse.
- `create extension if not exists ltree` and `hstore` run in the migrations. Both
  are trusted extensions, so a database owner can install them without a
  superuser; a CI database needs the same two lines to have run.
- The ontology is a row too, from the signed pack rather than from a file read:
  `ontologies(id, version, repo, signed_by, doc jsonb)` is seeded by
  `cargo xtask serve seed` through `Bundle::load`, so a row exists only for
  conventions a signature covered. Its document stays whole in `jsonb` — a column
  per field would bake in a format that is still moving.
- The projection is an index over the artifacts, not a second source of truth.
  Deleting every table costs a `facty:sync`, not data.
- Refreshing is what `facty:sync` does; no page load triggers it. When a job
  queue drives the loops (ADR-0021's orchestration state), that is where the
  refresh belongs.
