//! Which half of the loop a slice is in.
//!
//! A rung is a diamond, so the stage alone says where the work is but not what
//! kind of work it is. This column holds `diverge` or `converge`, and the drift
//! test is what forced it to exist once `Experiment` grew the field.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("strategy_experiments", |table| {
            table.string("mode").default("diverge");
        })
        .await
}
