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

/// The list, newest first, with the repository it was read from.
#[derive(Serialize)]
pub struct Index {
    pub rows: Vec<ReviewRow>,
    pub count: usize,
    pub root: String,
    pub problem: Option<String>,
}

fn index_data() -> Index {
    let (rows, root, problem) = match root::find() {
        Ok(dir) => match reviews::list(&dir) {
            Ok(rows) => (rows, dir.display().to_string(), None),
            Err(e) => (Vec::new(), dir.display().to_string(), Some(e.to_string())),
        },
        Err(e) => (Vec::new(), String::new(), Some(e.to_string())),
    };
    Index {
        count: rows.len(),
        rows,
        root,
        problem,
    }
}

pub async fn index() -> View {
    view("reviews", index_data())
}

pub async fn index_json() -> Json<serde_json::Value> {
    let data = index_data();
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
    let found = root::find().map_err(|e| laravel::abort_with(503, e.to_string()))?;
    let card = reviews::card(&found, &key, number)
        .map_err(|e| laravel::abort_with(404, format!("no review of {key} #{number}: {e}")))?;
    Ok(view("review", card))
}

pub async fn show_json(Params((key, number)): Params<(String, u64)>) -> laravel::Result<Json<ReviewCard>> {
    let found = root::find().map_err(|e| laravel::abort_with(503, e.to_string()))?;
    let card = reviews::card(&found, &key, number)
        .map_err(|e| laravel::abort_with(404, format!("no review of {key} #{number}: {e}")))?;
    Ok(Json(card))
}
