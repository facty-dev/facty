use laravel::Error;
use laravel::console::{Console, command};

use crate::root;
use crate::services::retrieval::{self, DIMENSIONS};

/// Read the corpus, then embed whatever has no vector yet.
///
/// Two steps in one command because they answer one question — *is the corpus usable for
/// retrieval* — and because the order matters: ingesting first means the embed pass sees
/// the reviews written since the last run.
///
/// Embedding is a model call, so it obeys the one-client rule (ADR-0033 §5): the cache
/// pins each vector, the call is written to `llm-calls.jsonl`, and without `FACTY_SENSE=live`
/// a miss is *reported* rather than generated. That is the whole reason this is a command
/// somebody runs rather than a step inside a build: spend should be a decision, not a
/// side effect.
#[command("facty:embed")]
pub async fn facty_embed(console: &mut Console) -> laravel::Result<()> {
    let root = root::configured().map_err(|e| Error::msg(e.to_string()))?;

    let (rows, settled) = retrieval::ingest(&root).await.map_err(Error::msg)?;
    console.info(format!(
        "Read {rows} work product(s) from {} — {settled} settled by a landing, {} unsettled.",
        root.display(),
        rows - settled
    ));

    let pending = retrieval::unembedded().await.map_err(Error::msg)?;
    if pending.is_empty() {
        console.success(format!(
            "Every work product has a {DIMENSIONS}-dimension vector; the neighbourhood is usable."
        ));
        return Ok(());
    }

    // The claims cache, which is also the vectors' cache: one client, one cache, one
    // ledger. A vector filed anywhere else would be spend nobody can account for.
    let mut cache = facty_gate::SenseCache::new(&root.join(".facty/claims"));
    cache.op = "embed".into();

    let (mut embedded, mut gaps) = (0, 0);
    let mut failures = Vec::new();
    for (id, text) in &pending {
        match cache.vector(text) {
            Ok(vector) if vector.len() != DIMENSIONS => failures.push(format!(
                "{id}: the model returned {} dimensions, and this corpus stores {DIMENSIONS}",
                vector.len()
            )),
            Ok(vector) => match retrieval::embed(id, &vector, &cache.model).await {
                Ok(()) => embedded += 1,
                Err(e) => failures.push(format!("{id}: {e}")),
            },
            // Not an error: a vector that was never asked for is a gap, and a gap is
            // reported rather than filled.
            Err(facty_gate::GateError::Unpinned(_)) => gaps += 1,
            Err(e) => failures.push(format!("{id}: {e}")),
        }
    }

    if embedded > 0 {
        console.success(format!(
            "Embedded {embedded} work product(s) with {} — {} token(s) paid.",
            cache.model,
            cache.tokens()
        ));
    }
    if gaps > 0 {
        console.warn(format!(
            "{gaps} work product(s) have no pinned vector. Set FACTY_SENSE=live to pay for \
             them, or leave them: a row with no vector is a work product the neighbourhood \
             cannot reach, which is a gap a page can show."
        ));
    }
    for failure in &failures {
        console.error(failure.clone());
    }
    if !failures.is_empty() {
        return Err(Error::msg(format!(
            "{} work product(s) could not be embedded",
            failures.len()
        )));
    }

    Ok(())
}
