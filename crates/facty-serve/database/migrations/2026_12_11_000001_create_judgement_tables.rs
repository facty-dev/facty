//! The judgement as rows, so a claim can be counted across every review.
//!
//! A review record stays an artifact under `.facty/reviews/` (ADR-0021): it is
//! what a person opens to see why one pull request was refused. This schema
//! answers the question a directory of records cannot — which claim blocks us
//! most often, and does the evidence ever retire it — which is how the ontology
//! gets discovered rather than assumed.
//!
//! A frame's slots are `hstore`, not columns. The slot vocabulary is the part
//! that grows: `claim` and `observed` are what the gate fills today, and a gate
//! that starts recording a falsifier adds a slot name, not a migration. hstore
//! is the right shape for that — a flat string map, indexed, queryable with `?`
//! and `->`, and without the per-row parse cost of a JSON document. `state` and
//! `position` stay columns because they answer every query the screen makes.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // A database owner may create a trusted extension, so neither of these
    // needs a superuser.
    tx.query("create extension if not exists hstore")
        .statement()
        .await?;

    tx.schema()
        .create("judgement_runs", |table| {
            table.string("id").primary();
            table.string("repo").index();
            table.big_integer("number");
            table.string("head").nullable();
            table.string("experiment").nullable().index();
            table.string("verdict").index();
            table.text("summary");
            table.integer("calls");
            table.big_integer("tokens");
            table.string("reviewed_at");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("judgement_frames", |table| {
            table.id();
            table.string("run_id").index();
            table.small_integer("position");
            table.string("state").index();
            table.timestamps();

            table
                .foreign(["run_id"])
                .references("judgement_runs", ["id"])
                .cascade_on_delete();
        })
        .await?;

    // The slot map is added by hand because the builder has no hstore column
    // type. A GIN index answers `slots ? 'falsifier'` and `slots @> ...` without
    // reading the table, which is what makes the vocabulary cheap to query.
    tx.query("alter table judgement_frames add column slots hstore not null default ''::hstore")
        .statement()
        .await?;
    tx.query("create index judgement_frames_slots_gin on judgement_frames using gin (slots)")
        .statement()
        .await?;

    Ok(())
}
