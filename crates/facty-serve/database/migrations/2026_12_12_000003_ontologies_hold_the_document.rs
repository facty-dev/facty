//! The ontology row carries the pack's document instead of a projection of it.
//!
//! `2026_12_12_000002` first created this table with a column per ontology
//! field, and that file was later rewritten to store the document whole. A
//! database that had already run the first shape kept its columns, and the app
//! then asked for a column it did not have. Migrations are append-only, so the
//! change lands here, guarded, and a database created before the rewrite and
//! one created after it end up identical.
//!
//! Every statement is a literal because the framework's `SqlSafeStr` accepts a
//! static string and nothing else; that guard is worth the repetition.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ontologies DROP COLUMN IF EXISTS source_pattern")
        .statement()
        .await?;
    tx.query("ALTER TABLE ontologies DROP COLUMN IF EXISTS source_language")
        .statement()
        .await?;
    tx.query("ALTER TABLE ontologies DROP COLUMN IF EXISTS tests_pattern")
        .statement()
        .await?;
    tx.query("ALTER TABLE ontologies DROP COLUMN IF EXISTS tests_framework")
        .statement()
        .await?;
    tx.query("ALTER TABLE ontologies DROP COLUMN IF EXISTS tests_tokens")
        .statement()
        .await?;
    tx.query("ALTER TABLE ontologies DROP COLUMN IF EXISTS config_patterns")
        .statement()
        .await?;
    tx.query("ALTER TABLE ontologies DROP COLUMN IF EXISTS other_trees")
        .statement()
        .await?;
    tx.query("ALTER TABLE ontologies ADD COLUMN IF NOT EXISTS doc jsonb")
        .statement()
        .await?;
    // A row written by the earlier shape has no document and cannot be turned
    // back into one. The seeder writes it again from the signed pack, which is
    // the artifact either way.
    tx.query("DELETE FROM ontologies WHERE doc IS NULL").statement().await?;
    tx.query("ALTER TABLE ontologies ALTER COLUMN doc SET NOT NULL")
        .statement()
        .await?;
    Ok(())
}
