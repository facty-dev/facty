//! The document as rows: its ten sections, the lines inside them, and the
//! findings they were built from.
//!
//! `judgement_frames` answers *which claim keeps blocking us*. This schema
//! answers the two questions the sections raise and a directory of documents
//! cannot: does a section ever come out empty (a section nobody reads), and is
//! the mix of findings moving — fewer `hard`, more `note` — since the
//! disposition policy is tuned on exactly that ratio.
//!
//! A section keeps its `position` and its `heading` because both are part of the
//! document's promise to a reader (ADR-0035 §1): the order is the argument, and
//! the heading is what the reader is asked. Storing only the key would let a
//! later heading change silently rewrite every past verdict's rendering.
//!
//! `emptied` is a column rather than `lines = 0` because they say different
//! things: a section with no lines renders its `empty` sentence, and that
//! sentence is the answer the reader got.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("judgement_sections", |table| {
            table.id();
            table.string("run_id").index();
            table.small_integer("position");
            table.string("section").index();
            table.string("heading");
            table.text("question");
            table.boolean("emptied");
            table.small_integer("lines");
            table.timestamps();

            table
                .foreign(["run_id"])
                .references("judgement_runs", ["id"])
                .cascade_on_delete();
        })
        .await?;

    // One row per line a person reads, in the order they read it. The tone is
    // the only thing a line carries beyond its words, and it is what makes
    // "how often did a claim fail" answerable without parsing prose.
    tx.schema()
        .create("judgement_lines", |table| {
            table.id();
            table.string("run_id");
            table.string("section");
            table.small_integer("position");
            table.text("text");
            table.string("tone").index();
            table.timestamps();

            table
                .foreign(["run_id"])
                .references("judgement_runs", ["id"])
                .cascade_on_delete();
        })
        .await?;

    // A finding is an entity, not a line: it has a kind, a claim and a source,
    // and the disposition policy is argued from the counts of those.
    tx.schema()
        .create("judgement_findings", |table| {
            table.id();
            table.string("run_id").index();
            table.small_integer("position");
            table.string("fact");
            table.string("claim").index();
            table.text("statement");
            table.string("kind").index();
            table.string("source");
            table.timestamps();

            table
                .foreign(["run_id"])
                .references("judgement_runs", ["id"])
                .cascade_on_delete();
        })
        .await?;

    // What a sync last projected, so a screen can tell a fresh projection from a
    // stale one instead of showing a confident zero. The digest is the whole
    // mechanism: it names the artifacts the rows were derived from, so a change
    // to any of them is visible without a clock, an mtime or a git call.
    tx.schema()
        .create("projection_syncs", |table| {
            table.string("name").primary();
            table.string("digest");
            table.big_integer("rows");
            table.string("at");
            table.timestamps();
        })
        .await?;

    Ok(())
}
