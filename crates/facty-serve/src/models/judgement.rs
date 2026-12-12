//! The judgement, as rows: one run per reviewed pull request, and the frames
//! the verdict was built from.
//!
//! A frame's slots are an `hstore` column, which no model field can express in
//! `laravel-rust` 0.3.0 — the model type table has no map of strings to strings.
//! That constraint happens to fit the workload: a run is an entity a screen
//! loads by key, so it is a model, while frames are read in aggregates across
//! every run, so they are a `db::FromRow` struct over an explicit column list
//! (`src/services/judgement.rs`). Naming the reason here so the absence of a
//! `JudgementFrame` model reads as a decision rather than an oversight.

use laravel::model::model;
use laravel::time::Timestamp;

/// One gate run over one pull request, keyed `owner/repo#number`.
///
/// The frames are not a `HasMany` relation: the child table carries an hstore
/// column, so reading it needs a projection (`slots -> 'claim'`), not a model.
/// [`crate::services::judgement::frames_of`] is that read.
#[model]
pub struct JudgementRun {
    pub id: String,
    pub repo: String,
    pub number: i64,
    pub head: Option<String>,
    /// The slice this change was meant to move, when the tree says.
    pub experiment: Option<String>,
    pub verdict: String,
    pub summary: String,
    /// Model calls this decision consumed. A replayed verdict paid for none.
    pub calls: i32,
    pub tokens: i64,
    /// The record's own timestamp, kept as text: re-parsing it into a column
    /// would be a second opinion about what the artifact said.
    pub reviewed_at: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
