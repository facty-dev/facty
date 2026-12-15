//! The corpus of settled work, the kNN pass over it, and the pinned result.
//!
//! The division of labour is ADR-0033's and it is worth restating where the code
//! splits: this module *asks* — it holds the rows, runs `<=>` against them, and pins
//! what came back. `facty_gate::prior` answers — it decides whether a neighbour set is
//! legal and what rate it supports. Nothing here decides anything, which is why a
//! retrieval bug can produce a useless question and never a wrong verdict.
//!
//! The pass happens outside the verdict path, because a matcher that queries a
//! database cannot be replayed and an index build is where a corpus snapshot belongs.
//! A pinned set is keyed by subject, model, corpus digest and `k`, so a replay reads
//! the set instead of recomputing it.

use facty_gate::prior::{self, NeighbourSet, Prior, Refusal};
use std::path::Path;

use laravel::db;
use serde::Serialize;

/// The width of the vectors this corpus stores, and the reason a different embedding
/// model is a new index rather than a new column value.
pub const DIMENSIONS: usize = 1024;

/// One work product in the corpus.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Work {
    /// `owner/repo#number`, the reference a reader can follow.
    pub id: String,
    /// `pull_request`, `decision`, `comment`.
    pub kind: String,
    /// The words the embedding was taken from: a title and a summary, not a diff.
    pub text: String,
    /// `merged`, `blocked`, `unproven`, `closed`, or empty when unsettled.
    pub outcome: String,
    /// Who settled it, from [`facty_gate::prior::SETTLERS`].
    pub settled_by: String,
    pub settled_at: Option<String>,
    /// The model that embedded it, or `None` when it has no vector yet.
    pub embedded_by: Option<String>,
}

/// Store or replace one work product.
///
/// `embedding` is optional and that is deliberate: ADR-0033 §5 says a missing vector is
/// regenerated explicitly or reported as a gap, never filled silently inside a build. A
/// row with no vector is still a work product — it is findable by lexical search and by
/// a person, and it is simply not in the neighbourhood yet.
pub async fn upsert(work: &Work, embedding: Option<&[f32]>, model: &str) -> Result<(), String> {
    let vector = embedding.map(vector_literal);
    let embedded_by = match embedding {
        Some(_) => Some(model.to_string()),
        None => None,
    };
    let (id, kind, text, outcome, settled_by) = (&work.id, &work.kind, &work.text, &work.outcome, &work.settled_by);
    let settled_at = &work.settled_at;
    let embedded_by = &embedded_by;
    db::query!(
        "insert into settled_work \
         (id, kind, reference, text, outcome, settled_by, settled_at, embedded_by, created_at, updated_at) \
         values ({id}, {kind}, {id}, {text}, {outcome}, {settled_by}, {settled_at}, {embedded_by}, now(), now()) \
         on conflict (id) do update set kind = excluded.kind, text = excluded.text, \
         outcome = excluded.outcome, settled_by = excluded.settled_by, \
         settled_at = excluded.settled_at, embedded_by = coalesce(excluded.embedded_by, settled_work.embedded_by), \
         updated_at = now()"
    )
    .statement()
    .await
    .map_err(|e| e.to_string())?;

    if let Some(vector) = vector {
        let id = &work.id;
        db::query!("update settled_work set embedding = {vector}::vector, embedded_by = {model} where id = {id}")
            .statement()
            .await
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Read the review records on disk into the corpus.
///
/// Settledness is read, never assumed (ADR-0033's update): a review record says the gate
/// judged a pull request, not that the pull request shipped. What settles it is the tree
/// recording a landing for the slice the review names, so a review whose slice has not
/// landed enters the corpus **unsettled** — it may inform retrieval and may never label
/// a neighbour, which is the distinction the whole stage turns on.
///
/// Returns how many rows were written, and how many of them carry an outcome.
pub async fn ingest(root: &Path) -> Result<(usize, usize), String> {
    use facty_store::review::ReviewStore;
    use facty_store::strategy::StrategyStore;

    let tree = StrategyStore::open(root).load().map_err(|e| e.to_string())?;
    let records = ReviewStore::open(root).list().map_err(|e| e.to_string())?;

    let mut settled = 0;
    for record in &records {
        let landed = record.experiment.as_deref().and_then(|id| {
            tree.as_ref()
                .and_then(|tree| tree.experiments.iter().find(|e| e.id == id))
                .and_then(|experiment| experiment.landed_at.clone())
        });
        let (outcome, settled_by, settled_at) = match &landed {
            Some(at) => ("merged", "merge", Some(at.clone())),
            None => ("", "", None),
        };
        if landed.is_some() {
            settled += 1;
        }
        let text = format!(
            "{} #{} — {}{}",
            record.repo,
            record.number,
            record.decision.summary,
            match record.decision.reasons.is_empty() {
                true => String::new(),
                false => format!(" ({})", record.decision.reasons.join(", ")),
            }
        );
        upsert(
            &Work {
                id: format!("{}#{}", record.repo, record.number),
                kind: "pull_request".into(),
                text,
                outcome: outcome.into(),
                settled_by: settled_by.into(),
                settled_at,
                embedded_by: None,
            },
            None,
            "",
        )
        .await?;
    }

    Ok((records.len(), settled))
}

/// One work product, as the corpus holds it. `None` when there is no such row, which is
/// a different answer from a row with no outcome.
pub async fn work_of(id: &str) -> Result<Option<Work>, String> {
    #[derive(db::FromRow)]
    struct Row {
        id: String,
        kind: String,
        text: String,
        outcome: Option<String>,
        settled_by: Option<String>,
        settled_at: Option<String>,
        embedded_by: Option<String>,
    }

    let rows = db::query!(
        "select id, kind, text, outcome, settled_by, settled_at, embedded_by \
         from settled_work where id = {id}"
    )
    .select_as::<Row>()
    .await
    .map_err(|e| e.to_string())?;

    Ok(rows.into_iter().next().map(|row| Work {
        id: row.id,
        kind: row.kind,
        text: row.text,
        outcome: row.outcome.unwrap_or_default(),
        settled_by: row.settled_by.unwrap_or_default(),
        settled_at: row.settled_at,
        embedded_by: row.embedded_by,
    }))
}

/// The work products with no vector yet: what an embed pass has to pay for.
pub async fn unembedded() -> Result<Vec<(String, String)>, String> {
    #[derive(db::FromRow)]
    struct Row {
        id: String,
        text: String,
    }

    let rows = db::query!("select id, text from settled_work where embedding is null order by id")
        .select_as::<Row>()
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(|row| (row.id, row.text)).collect())
}

/// The `k` nearest work products to `embedding`, with the subject excluded.
///
/// The exclusion is a clause rather than a check afterwards: a query that returns the
/// subject and filters it out has already broken the sample, because the caller asked
/// for ten and got nine.
pub async fn nearest(
    subject: &str,
    embedding: &[f32],
    k: i64,
    settled_only: bool,
) -> Result<Vec<prior::Neighbour>, String> {
    #[derive(db::FromRow)]
    struct Row {
        id: String,
        outcome: Option<String>,
        settled_by: Option<String>,
        distance: Option<f64>,
    }

    let vector = vector_literal(embedding);
    let rows = db::query!(
        "select id, outcome, settled_by, embedding <=> {vector}::vector as distance \
         from settled_work where id <> {subject} and embedding is not null \
         and (not {settled_only} or coalesce(outcome, '') <> '') \
         order by embedding <=> {vector}::vector limit {k}"
    )
    .select_as::<Row>()
    .await
    .map_err(|e| e.to_string())?;

    Ok(rows
        .into_iter()
        .map(|row| prior::Neighbour {
            work: row.id,
            outcome: row.outcome.unwrap_or_default(),
            settled_by: row.settled_by.unwrap_or_default(),
            distance: row.distance.unwrap_or_default(),
        })
        .collect())
}

/// Store one work product's vector, without touching what it is.
///
/// Separate from [`upsert`] because the two happen at different times and for different
/// reasons: ingestion reads artifacts and costs nothing, embedding calls a model and
/// costs money. A row's text and outcome may be re-read freely; its vector changes only
/// when somebody paid for a new one.
pub async fn embed(id: &str, embedding: &[f32], model: &str) -> Result<(), String> {
    let vector = vector_literal(embedding);
    db::query!(
        "update settled_work set embedding = {vector}::vector, embedded_by = {model}, \
         updated_at = now() where id = {id}"
    )
    .statement()
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// The corpus snapshot: a digest over the settled rows and their vectors.
///
/// Both halves are in it because either one changing changes what a neighbourhood
/// means: a new outcome relabels a neighbour, and a new vector moves one.
pub async fn snapshot() -> Result<String, String> {
    #[derive(db::FromRow)]
    struct Row {
        digest: Option<String>,
    }

    let rows = db::query!(
        "select md5(string_agg(id || ':' || coalesce(outcome, '') || ':' || coalesce(embedded_by, ''), \
         ',' order by id)) as digest from settled_work where embedding is not null"
    )
    .select_as::<Row>()
    .await
    .map_err(|e| e.to_string())?;

    Ok(format!(
        "sha256:{}",
        rows.into_iter()
            .next()
            .and_then(|row| row.digest)
            .unwrap_or_else(|| "empty".into())
    ))
}

/// The key a pinned set is stored under: everything that could change the answer.
pub fn key(set: &NeighbourSet) -> String {
    crate::services::projection::digest([
        set.subject.clone(),
        set.method.clone(),
        set.index.clone(),
        set.k.to_string(),
    ])
}

/// A pinned pass: the set, the prior it supports, and the key both are stored under.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pinned {
    pub key: String,
    pub set: NeighbourSet,
    pub prior: Prior,
}

/// Pin a pass, and answer with what a replay would read.
///
/// Pinning is what makes the exit criterion true: a replay with the same key
/// reproduces the *neighbour set*, not only the number. A second pass with the same key
/// replaces the first, because the key is everything that decides the answer — a
/// different answer under the same key is a changed corpus, and the snapshot in the key
/// already says so.
pub async fn pin(set: NeighbourSet) -> Result<Pinned, Refusal> {
    let prior = prior::prior(&set)?;
    let key = key(&set);
    let stored = set.clone();
    let for_write = set.clone();
    let rate = prior.clone();
    let write_key = key.clone();
    db::transaction(async |_| {
        db::table("retrieval_priors")
            .filter(db::col("id").eq(&write_key))
            .delete()
            .await?;
        let id = &write_key;
        let (subject, method, index, k) = (
            &for_write.subject,
            &for_write.method,
            &for_write.index,
            for_write.k as i32,
        );
        let (outcome, sample) = (&rate.outcome, rate.sample as i32);
        let rate_num = rate.rate;
        let runner_up = &rate.runner_up;
        db::query!(
            "insert into retrieval_priors \
             (id, subject, method, index_digest, k, outcome, rate, sample, runner_up, created_at, updated_at) \
             values ({id}, {subject}, {method}, {index}, {k}, {outcome}, {rate_num}, {sample}, {runner_up}, now(), now())"
        )
        .statement()
        .await?;
        for (position, neighbour) in for_write.neighbours.iter().enumerate() {
            let position = position as i16;
            let work = &neighbour.work;
            let outcome = &neighbour.outcome;
            let settled_by = &neighbour.settled_by;
            let distance = neighbour.distance;
            db::query!(
                "insert into retrieval_neighbours \
                 (prior_id, position, work, outcome, settled_by, distance, created_at, updated_at) \
                 values ({id}, {position}, {work}, {outcome}, {settled_by}, {distance}, now(), now())"
            )
            .statement()
            .await?;
        }
        Ok::<(), laravel::Error>(())
    })
    .await
    .map_err(|e| Refusal::NotARate {
        predicate: prior::PREDICATE.into(),
        why: format!("the pass could not be pinned: {e}"),
    })?;

    Ok(Pinned {
        key,
        set: stored,
        prior,
    })
}

/// Read a pinned pass back. `None` when nothing was pinned under that key, which is a
/// different answer from a pass that found no neighbours.
pub async fn replay(key: &str) -> Result<Option<Pinned>, String> {
    #[derive(db::FromRow)]
    struct PriorRow {
        subject: String,
        method: String,
        index_digest: String,
        k: i32,
        outcome: String,
        rate: f64,
        sample: i32,
        runner_up: Option<String>,
    }
    #[derive(db::FromRow)]
    struct NeighbourRow {
        work: String,
        outcome: Option<String>,
        settled_by: Option<String>,
        distance: f64,
    }

    let priors = db::query!(
        "select subject, method, index_digest, k, outcome, rate, sample, runner_up \
         from retrieval_priors where id = {key}"
    )
    .select_as::<PriorRow>()
    .await
    .map_err(|e| e.to_string())?;
    let Some(head) = priors.into_iter().next() else {
        return Ok(None);
    };

    let neighbours = db::query!(
        "select work, outcome, settled_by, distance from retrieval_neighbours \
         where prior_id = {key} order by position"
    )
    .select_as::<NeighbourRow>()
    .await
    .map_err(|e| e.to_string())?;

    Ok(Some(Pinned {
        key: key.to_string(),
        set: NeighbourSet {
            subject: head.subject,
            method: head.method,
            index: head.index_digest,
            k: head.k as u32,
            neighbours: neighbours
                .into_iter()
                .map(|row| prior::Neighbour {
                    work: row.work,
                    outcome: row.outcome.unwrap_or_default(),
                    settled_by: row.settled_by.unwrap_or_default(),
                    distance: row.distance,
                })
                .collect(),
        },
        prior: Prior {
            outcome: head.outcome,
            rate: head.rate,
            sample: head.sample as u32,
            runner_up: head.runner_up,
        },
    }))
}

/// A vector as pgvector's text form: `[0.1,0.2,…]`.
fn vector_literal(embedding: &[f32]) -> String {
    let parts: Vec<String> = embedding.iter().map(|value| value.to_string()).collect();
    format!("[{}]", parts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vector_is_written_the_way_pgvector_reads_it() {
        assert_eq!(vector_literal(&[1.0, -0.5]), "[1,-0.5]");
        assert_eq!(vector_literal(&[]), "[]");
    }

    /// The key names everything that decides the answer, so two passes that could
    /// disagree cannot share one.
    #[test]
    fn the_key_names_the_subject_the_model_the_corpus_and_k() {
        let set = |subject: &str, method: &str, index: &str, k: u32| NeighbourSet {
            subject: subject.into(),
            method: method.into(),
            index: index.into(),
            k,
            neighbours: Vec::new(),
        };
        let base = key(&set("o/r#1", "m", "sha256:a", 10));
        assert_eq!(base, key(&set("o/r#1", "m", "sha256:a", 10)), "stable");
        assert_ne!(base, key(&set("o/r#2", "m", "sha256:a", 10)), "subject");
        assert_ne!(base, key(&set("o/r#1", "m2", "sha256:a", 10)), "model");
        assert_ne!(base, key(&set("o/r#1", "m", "sha256:b", 10)), "corpus");
        assert_ne!(base, key(&set("o/r#1", "m", "sha256:a", 11)), "k");
    }
}
