//! The review list and the review card.
//!
//! Both screens read review records the gate already wrote ([`crate::reviews`]).
//! Nothing here runs a gate or spends a token: showing a review is free, and
//! that is the reason the record exists.

use laravel::prelude::*;
use laravel::routing::Params;
use laravel::view::View;
use serde::Serialize;

use crate::reviews::{self, ReviewCard, ReviewRow};
use crate::root;
use crate::services::judgement::{self, ClaimRow};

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
    pub claims_note: Option<String>,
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
        claims_note: None,
    }
}

/// Add the claim counts, and say why they are missing when they are.
///
/// A review record is an artifact the gate wrote; the counts come from the
/// projection of those records. An empty projection with records on disk is not
/// "nothing blocks us" — it is a projection nobody has refreshed, and the page
/// has to tell the two apart.
async fn with_claims(mut data: Index) -> Index {
    match judgement::claims().await {
        Ok(claims) if !claims.is_empty() => data.claims = claims,
        Ok(_) if data.count > 0 => {
            data.claims_note = Some(
                "The verdicts on disk have not been counted yet. Run `cargo xtask serve sync` and this table fills from the projection."
                    .to_string(),
            )
        }
        Ok(_) => {}
        Err(e) => data.claims_note = Some(format!("The claim counts could not be read: {e}")),
    }
    data
}

pub async fn index() -> View {
    view("reviews", with_claims(index_data()).await)
}

pub async fn index_json() -> Json<serde_json::Value> {
    let data = with_claims(index_data()).await;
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
