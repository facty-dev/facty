//! The signed ontology packs, as rows.
//!
//! The pack under `bundles/` stays the artifact. This table follows the plain
//! Laravel shape for it: a key, the few facts a screen filters on, and the
//! document as `jsonb`. The ontology's own shape is deliberately not projected
//! into columns — it is about to change, and a migration per field is not the
//! point of a seed.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ontologies", |table| {
            table.string("id").primary();
            table.string("version");
            table.string("repo").index();
            /// The key that signed the pack: a row is evidence that this key
            /// vouched for these conventions.
            table.string("signed_by");
            table.jsonb("doc");
            table.timestamps();
        })
        .await
}
