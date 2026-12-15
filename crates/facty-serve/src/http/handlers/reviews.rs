//! The review list and the review card.
//!
//! Both screens read review records the gate already wrote ([`crate::reviews`]).
//! Nothing here runs a gate or spends a token: showing a review is free, and
//! that is the reason the record exists.

use laravel::prelude::*;
use laravel::routing::Params;
use laravel::view::View;
use serde::Serialize;

use crate::policy;
use crate::reviews::{self, ReviewCard, ReviewRow};
use crate::root;
use crate::services::judgement::{self, ClaimRow, SectionCensus};

/// One kind of finding, with the words a reader needs and the counts the
/// projection holds.
#[derive(Serialize)]
pub struct KindView {
    pub kind: String,
    /// What kind of thing it is — the same sentence the policy page gives.
    pub meaning: String,
    pub findings: i64,
    pub claims: i64,
    pub verdicts: i64,
}

/// The list, newest first, with the repository it was read from.
#[derive(Serialize)]
pub struct Index {
    pub rows: Vec<ReviewRow>,
    pub count: usize,
    /// How many of them the gate did not settle on its own.
    pub waiting: usize,
    pub root: String,
    pub problem: Option<String>,
    /// Every claim the gate has evaluated, counted across the reviews that were
    /// projected. Empty until `facty:sync` has run, which the page says plainly
    /// instead of showing a confident zero.
    pub claims: Vec<ClaimRow>,
    /// The kinds of finding, counted: the table the disposition policy is
    /// argued from.
    pub kinds: Vec<KindView>,
    /// The ten sections, counted across every projected verdict.
    pub sections: Vec<SectionCensus>,
    /// Can this page be trusted to be about the records on disk? The sentence
    /// says which of the three states the projection is in.
    pub watermark: String,
    pub watermark_tone: &'static str,
}

fn index_data() -> Index {
    let (rows, root, problem) = match root::configured() {
        Ok(dir) => match reviews::list(&dir) {
            Ok(rows) => (rows, dir.display().to_string(), None),
            Err(e) => (Vec::new(), dir.display().to_string(), Some(e.to_string())),
        },
        Err(e) => (Vec::new(), String::new(), Some(e.to_string())),
    };
    Index {
        waiting: rows.iter().filter(|row| row.waiting).count(),
        count: rows.len(),
        rows,
        root,
        problem,
        claims: Vec::new(),
        kinds: Vec::new(),
        sections: Vec::new(),
        watermark: String::new(),
        watermark_tone: "ok",
    }
}

/// Add what the projection holds, and say plainly whether it is still about the
/// records on disk.
///
/// A review record is an artifact the gate wrote; the counts come from the
/// projection of those records. An empty projection with records on disk is not
/// "nothing blocks us" — it is a projection nobody has refreshed, and the page has
/// to tell the two apart. That is what the watermark is for, so it is read once and
/// speaks for all three tables.
async fn with_projection(mut data: Index) -> Index {
    let found = root::configured().ok();
    match (found.as_deref(), judgement::claims().await) {
        (Some(_), Ok(claims)) => data.claims = claims,
        // A database that will not answer is a state, not a crash: the list of
        // records still renders, and the page says what is missing.
        (_, Err(e)) => data.watermark = format!("The projection could not be read: {e}"),
        // No checkout to read records from: `problem` already says so.
        (None, Ok(_)) => {}
    }

    if let Ok(kinds) = judgement::findings_by_kind().await {
        data.kinds = kinds
            .into_iter()
            .map(|row| KindView {
                meaning: policy::meaning(facty_gate::judgment::Kind::named(&row.kind)).to_string(),
                kind: row.kind,
                findings: row.findings,
                claims: row.claims,
                verdicts: row.verdicts,
            })
            .collect();
    }

    if let Ok(sections) = judgement::section_census().await {
        data.sections = sections;
    }

    if let Some(dir) = found {
        let watermark = judgement::watermark(&dir).await;
        data.watermark = watermark.saying("verdicts");
        data.watermark_tone = watermark.tone();
    }
    data
}

pub async fn index() -> View {
    view("reviews", with_projection(index_data()).await)
}

pub async fn index_json() -> Json<serde_json::Value> {
    let data = with_projection(index_data()).await;
    Json(serde_json::json!({
        "count": data.count,
        "root": data.root,
        "problem": data.problem,
        "reviews": data.rows,
    }))
}

/// One review. A missing record is a 404 rather than an empty card, because a
/// screenshot of a card that never existed would be a claim about a verdict.
pub async fn show(Params((key, number)): Params<(String, u64)>) -> laravel::Result<View> {
    let found = root::configured().map_err(|e| laravel::abort_with(503, e.to_string()))?;
    let card = reviews::card(&found, &key, number)
        .map_err(|e| laravel::abort_with(404, format!("no review of {key} #{number}: {e}")))?;
    Ok(view("review", card))
}

pub async fn show_json(Params((key, number)): Params<(String, u64)>) -> laravel::Result<Json<ReviewCard>> {
    let found = root::configured().map_err(|e| laravel::abort_with(503, e.to_string()))?;
    let card = reviews::card(&found, &key, number)
        .map_err(|e| laravel::abort_with(404, format!("no review of {key} #{number}: {e}")))?;
    Ok(Json(card))
}
