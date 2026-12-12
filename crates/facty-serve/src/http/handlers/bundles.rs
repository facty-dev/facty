//! The bundle catalog: every signed bundle on disk, verified or not.
//!
//! This was the front door until the queue took that place. A catalog answers
//! "what exists", which is a question somebody arrives with later, after they
//! know what needs them.

use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use crate::catalog::{self, BundleRow};
use crate::root;

/// The view's data, as a struct rather than `data!`, so the compiler checks
/// that every field the template reads is supplied (ADR-0023).
#[derive(Serialize)]
pub struct Bundles {
    pub count: usize,
    pub total_evidence: usize,
    pub bundles: Vec<BundleRow>,
    /// Why the catalog is empty, when it is empty for a reason a person can
    /// fix. An empty list on its own reads as "nothing here"; this says which
    /// directory was looked in and what to set.
    pub problem: Option<String>,
}

fn data() -> Bundles {
    let found = root::configured();
    let problem = found.as_ref().err().map(|e| e.to_string());
    let bundles = found.as_deref().map(catalog::bundles).unwrap_or_default();
    Bundles {
        count: bundles.len(),
        total_evidence: bundles.iter().map(|b| b.evidence).sum(),
        bundles,
        problem,
    }
}

pub async fn show() -> View {
    view("bundles", data())
}

pub async fn json() -> Json<serde_json::Value> {
    let data = data();
    Json(serde_json::json!({
        "count": data.count,
        "total_evidence": data.total_evidence,
        "bundles": data.bundles,
        "problem": data.problem,
    }))
}
