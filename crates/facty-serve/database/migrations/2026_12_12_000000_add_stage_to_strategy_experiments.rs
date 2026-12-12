//! The ladder a slice climbs, from spike to production.
//!
//! Added as its own migration because the drift test
//! (`crates/facty-serve/tests/schema.rs`) failed the moment `Experiment` grew a
//! `stage` field with no column to hold it — which is the guard working, not an
//! accident. Existing rows are spikes: every slice starts by retiring an
//! unknown, and a tree that predates the ladder should not claim more.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("strategy_experiments", |table| {
            // Not nullable: a slice always has a rung, and "no answer" would be
            // a fourth state nobody can act on.
            table.string("stage").default("spike").index();
        })
        .await
}
