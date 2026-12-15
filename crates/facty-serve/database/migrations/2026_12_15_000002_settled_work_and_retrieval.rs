//! Settled work products, their embeddings, and the prior a neighbourhood supports.
//!
//! ADR-0033 makes retrieval a sensing activity that produces ordinary facts: a kNN
//! pass over settled work turns a resemblance into *a rate with a sample*, and the
//! rate enters the decision where a model's probability could not. This schema is the
//! corpus and the pinned result of one pass over it.
//!
//! Three tables, and the split is the argument:
//!
//! - `settled_work` is the corpus, one row per work product with the outcome it was
//!   settled with. `outcome` empty means unsettled: it may inform retrieval and may
//!   never label a neighbour (ADR-0033 §3).
//! - `retrieval_priors` is one pinned pass, keyed by subject, model, corpus snapshot
//!   and `k`. That key is what makes a replay reproduce the *set* rather than
//!   recompute it, the same reason the sense cache is keyed by its prompt.
//! - `retrieval_neighbours` is the set itself. Pinning only the rate would reproduce a
//!   number and lose the evidence it was computed from, which is the one thing an
//!   audit trail may not do.
//!
//! The embedding column is `vector(1024)` because the model the cache is pinned to
//! produces 1024 dimensions. A model with another width is a *new index*, not a
//! migration: mixing two models' vectors in one column would make a distance between
//! them a number that means nothing.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // A database owner may create a trusted extension here, which is why this needs no
    // superuser. The dashboard is the only crate that reads a database, so the
    // extension arrives through the dashboard's own migrations.
    tx.query("create extension if not exists vector")
        .statement()
        .await?;

    tx.schema()
        .create("settled_work", |table| {
            table.string("id").primary();
            table.string("kind").index();
            table.string("reference").index();
            table.text("text");
            // `merged`, `blocked`, `unproven`, `closed`, or empty when unsettled.
            table.string("outcome").index();
            // `merge`, `person`, `run` or `model` — [`facty_gate::prior::SETTLERS`].
            table.string("settled_by");
            table.string("settled_at").nullable();
            table.string("embedded_by").nullable();
            table.timestamps();
        })
        .await?;

    // The vector column and its index are written by hand: the builder has no vector
    // type, and an HNSW index is not something its API expresses.
    tx.query("alter table settled_work add column embedding vector(1024)")
        .statement()
        .await?;
    tx.query(
        "create index settled_work_embedding on settled_work \
         using hnsw (embedding vector_cosine_ops)",
    )
    .statement()
    .await?;
    // The corpus snapshot: a digest over the settled rows an index was built from, so a
    // prior can say which corpus it was measured against. A partial index because an
    // unsettled row is not part of any snapshot worth naming.
    tx.query("create index settled_work_outcome on settled_work (outcome)")
        .statement()
        .await?;

    tx.schema()
        .create("retrieval_priors", |table| {
            table.string("id").primary();
            table.string("subject").index();
            table.string("method");
            table.string("index_digest");
            table.integer("k");
            table.string("outcome");
            table.double("rate");
            table.integer("sample");
            table.string("runner_up").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("retrieval_neighbours", |table| {
            table.id();
            table.string("prior_id").index();
            table.small_integer("position");
            table.string("work");
            table.string("outcome");
            table.string("settled_by");
            table.double("distance");
            table.timestamps();

            table
                .foreign(["prior_id"])
                .references("retrieval_priors", ["id"])
                .cascade_on_delete();
        })
        .await?;

    Ok(())
}
