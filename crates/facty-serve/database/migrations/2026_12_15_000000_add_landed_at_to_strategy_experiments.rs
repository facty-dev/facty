//! When a slice's work reached the trunk.
//!
//! The lifecycle's one state no other artifact implies: a passing decision says the gate
//! would merge, not that anybody did. The drift test is what forced the column to exist
//! once `Experiment` grew the field, which is the same way `mode` arrived.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("strategy_experiments", |table| {
            table.string("landed_at").nullable();
        })
        .await
}
