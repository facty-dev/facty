//! The intent tree as rows.
//!
//! `strategy/tree.json` stays the artifact: it is what replays beside a verdict
//! (ADR-0019, ADR-0021). These tables are its relational projection, declared
//! here because the dashboard owns the schema and a column is how a screen asks
//! "which slices are unproven" or "which pull requests back this problem"
//! without reading and parsing every file.
//!
//! Every column is a field of the artifact, flattened: a nested `passSignal`
//! becomes `measure`, `threshold_*` and `signal_source`, so a query never has to
//! open a JSON document to filter on what a signal measures. A test pins the
//! columns to the model, so a field added to the artifact without a migration
//! fails the build rather than drifting.
//!
//! Each node also carries `path`, its whole ancestry written as an ltree path:
//! `goal_1.opp_2.sol_1.exp_1` for a slice, `goal_1.opp_2` for the problem it
//! sits under. That is what makes a vertical slice a single value rather than a
//! join — "everything under this problem" is one `<@` against an index, and the
//! slices under a problem come back with their bets in tree order. The columns
//! stay `text` so a model read decodes them without knowing the extension
//! exists, and each index is on the cast, which is the same value.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // A database owner may create a trusted extension, so this needs no
    // superuser. ltree labels allow letters, digits and underscores only, which
    // is why the projection rewrites the dash in an id.
    tx.query("create extension if not exists ltree")
        .statement()
        .await?;

    // The outcome the work serves. A tree states one, so this table holds one
    // row per tree, and its path is the root of everything below.
    tx.schema()
        .create("strategy_goals", |table| {
            table.string("id").primary();
            table.text("statement");
            table.string("measure").nullable();
            table.string("horizon").nullable();
            table.string("status").index();
            table.text("path");
            table.timestamps();
        })
        .await?;

    // What is in the way, and what it costs. A problem may sit under another,
    // so the parent constraint defers to commit: a tree can be written in any
    // order and is still checked before it commits.
    tx.schema()
        .create("strategy_opportunities", |table| {
            table.string("id").primary();
            table.string("parent_id").nullable();
            table.text("statement");
            table.string("status").index();
            table.text("path");
            table.timestamps();

            table
                .foreign(["parent_id"])
                .references("strategy_opportunities", ["id"])
                .deferrable()
                .null_on_delete();
        })
        .await?;

    // The bet: what we would do about a problem.
    tx.schema()
        .create("strategy_solutions", |table| {
            table.string("id").primary();
            table.string("opportunity_id").index();
            table.text("statement");
            table.text("bet").nullable();
            table.string("status").index();
            table.text("path");
            table.timestamps();

            table
                .foreign(["opportunity_id"])
                .references("strategy_opportunities", ["id"])
                .cascade_on_delete();
        })
        .await?;

    // The bet, made falsifiable: one vertical slice, one readable signal.
    tx.schema()
        .create("strategy_experiments", |table| {
            table.string("id").primary();
            table.string("solution_id").index();
            table.text("statement");
            table.string("journey").nullable();
            table.string("spec").nullable();
            table.string("status").index();

            // The pass signal, flattened.
            table.text("measure");
            table.string("threshold_kind");
            table.double("threshold_number").nullable();
            table.string("threshold_text").nullable();
            table.string("signal_source");

            // The outcome, when the signal has been read.
            table.string("outcome_at").nullable();
            table.text("outcome_measured").nullable();
            table.string("outcome_status").nullable();
            table.string("outcome_artifact").nullable();

            table.text("path");
            table.timestamps();

            table
                .foreign(["solution_id"])
                .references("strategy_solutions", ["id"])
                .cascade_on_delete();
        })
        .await?;

    // Evidence, attached to any node. The owner is a pair of strings rather
    // than a foreign key because each node type has its own table while the
    // evidence vocabulary is one list: a `pull-request` reference means the same
    // thing under a problem as under a slice.
    tx.schema()
        .create("strategy_evidence", |table| {
            table.id();
            table.string("owner_type");
            table.string("owner_id");
            table.string("kind");
            table.string("reference");
            table.text("note").nullable();
            table.double("confidence");
            table.small_integer("position");
            table.timestamps();

            table.index(["owner_type", "owner_id"]);
            table.index("reference");
        })
        .await?;

    // One index per node type, because a subtree query starts at the type the
    // person asked about and reads down from there.
    for index in [
        "create index strategy_goals_path_gist on strategy_goals using gist ((path::ltree))",
        "create index strategy_opportunities_path_gist on strategy_opportunities using gist ((path::ltree))",
        "create index strategy_solutions_path_gist on strategy_solutions using gist ((path::ltree))",
        "create index strategy_experiments_path_gist on strategy_experiments using gist ((path::ltree))",
    ] {
        tx.query(index).statement().await?;
    }

    Ok(())
}
