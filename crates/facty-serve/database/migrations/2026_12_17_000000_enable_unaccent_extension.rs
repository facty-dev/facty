//! The extension the panel's search folds accents through.
//!
//! A panel table that searches text asks Postgres to match `unaccent(column)
//! ilike unaccent(term)`, so that typing "pho" finds "Phở" (Halogen's search
//! notes call this folding, D41). `unaccent` is an extension, and a database
//! without it answers a search with `function unaccent(character varying) does
//! not exist` — a dialog over the table rather than rows.
//!
//! It is a trusted extension, so the database's owner may create it without a
//! superuser, exactly as `ltree` and `hstore` are created by the migrations
//! beside this one. A checkout that never opens the dashboard does not need it;
//! the migrations run before the dashboard serves a page, so it is there.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("create extension if not exists unaccent")
        .statement()
        .await?;
    Ok(())
}
