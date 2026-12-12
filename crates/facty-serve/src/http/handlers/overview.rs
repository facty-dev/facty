//! The overview screen: every signed bundle on disk, verified or not.

use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use crate::catalog::{self, BundleRow};

/// The view's data, as a struct rather than `data!`, so the compiler checks
/// that every field the template reads is supplied (ADR-0023).
#[derive(Serialize)]
pub struct Overview {
    pub count: usize,
    pub total_evidence: usize,
    pub bundles: Vec<BundleRow>,
}

fn data() -> Overview {
    let bundles = catalog::bundles();
    Overview {
        count: bundles.len(),
        total_evidence: bundles.iter().map(|b| b.evidence).sum(),
        bundles,
    }
}

pub async fn show() -> View {
    view("overview", data())
}

pub async fn json() -> Json<serde_json::Value> {
    let data = data();
    Json(serde_json::json!({
        "count": data.count,
        "total_evidence": data.total_evidence,
        "bundles": data.bundles,
    }))
}
