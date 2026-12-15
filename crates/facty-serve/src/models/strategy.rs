//! The intent tree as rows.
//!
//! Each struct here is a node type of `facty_model::ost`, flattened into the
//! columns `database/migrations/2026_12_11_000000_create_strategy_tables.rs`
//! declares. Two rules keep the pair honest, and both are enforced by
//! `tests/schema.rs`:
//!
//! - every column is a field of the artifact, and every field that a screen
//!   filters on has a column, so a field added to the model without a migration
//!   fails the test instead of disappearing from the database;
//! - the projection writes columns and the artifact from one walk of the same
//!   object (`src/services/strategy.rs`), so a row cannot describe a slice the
//!   committed tree does not.
//!
//! A relationship field is not a column: `#[belongs_to]` and `#[has_many]` are
//! how a query reaches a parent without hand-writing a join.

use laravel::model::{BelongsTo, HasMany, model};
use laravel::time::Timestamp;

/// The outcome the work serves. One row per tree.
#[model]
pub struct StrategyGoal {
    pub id: String,
    pub statement: String,
    pub measure: Option<String>,
    pub horizon: Option<String>,
    pub status: String,
    /// The root of every path below it.
    pub path: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What is in the way.
#[model]
pub struct StrategyOpportunity {
    pub id: String,
    pub parent_id: Option<String>,
    pub statement: String,
    pub status: String,
    /// The node's ancestry as an ltree path, root first. Postgres answers
    /// "everything under this problem" with `<@` against a GiST index on the
    /// cast of this column, which is why the tree lives in one table rather
    /// than in a parent pointer alone.
    pub path: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    /// A problem under another problem. The key is nullable, so the relation is
    /// too: eager loading a missing parent must not fail the screen.
    #[belongs_to(foreign_key = "parent_id")]
    pub parent: BelongsTo<Option<StrategyOpportunity>>,

    #[has_many(foreign_key = "opportunity_id")]
    pub solutions: HasMany<StrategySolution>,
}

/// The bet: what we would do about a problem.
#[model]
pub struct StrategySolution {
    pub id: String,
    pub opportunity_id: String,
    pub statement: String,
    pub bet: Option<String>,
    pub status: String,
    /// `goal.opportunity.solution`, so a bet answers for its whole branch.
    pub path: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "opportunity_id")]
    pub opportunity: BelongsTo<StrategyOpportunity>,

    #[has_many(foreign_key = "solution_id")]
    pub experiments: HasMany<StrategyExperiment>,
}

/// The bet made falsifiable: one vertical slice, one readable signal.
#[model]
pub struct StrategyExperiment {
    pub id: String,
    pub solution_id: String,
    pub statement: String,
    pub journey: Option<String>,
    pub spec: Option<String>,
    pub status: String,

    /// How far the slice has gone: `spike`, `proof-of-principle`,
    /// `proof-of-concept` or `mvp`. The ladder is `facty_model::ost::Stage`; the
    /// column holds its word, so a screen and a file agree on the spelling.
    pub stage: String,
    /// Which half of the loop it is in at that rung: `diverge` or `converge`.
    pub mode: String,

    /// `pass_signal.measure`, in words.
    pub measure: String,
    /// `pass_signal.threshold`, kept as its kind plus one populated value, so
    /// the three shapes of a threshold stay lossless and stay queryable.
    pub threshold_kind: String,
    pub threshold_number: Option<f64>,
    pub threshold_text: Option<String>,
    /// The committed artifact that carries the value.
    pub signal_source: String,

    /// When the work reached the trunk, if it has. A merge is an event, and the
    /// lifecycle reads it: `in review` is a decision, `landed` is a merge.
    pub landed_at: Option<String>,

    /// The outcome, once the signal has been read.
    pub outcome_at: Option<String>,
    pub outcome_measured: Option<String>,
    pub outcome_status: Option<String>,
    pub outcome_artifact: Option<String>,

    /// The whole vertical slice as one value: `goal.opportunity.solution.slice`.
    pub path: String,

    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "solution_id")]
    pub solution: BelongsTo<StrategySolution>,
}

/// Evidence, attached to any node.
///
/// The owner is a pair of strings rather than a foreign key: each node type has
/// its own table, while the evidence vocabulary is one list — a `pull-request`
/// reference means the same thing under a problem as under a slice.
#[model(table = "strategy_evidence")]
pub struct StrategyEvidence {
    pub id: i64,
    pub owner_type: String,
    pub owner_id: String,
    pub kind: String,
    pub reference: String,
    pub note: Option<String>,
    pub confidence: f64,
    /// Where the item sat in the node's own list, so reading the rows back
    /// gives the artifact's order rather than whatever the database returns.
    pub position: i16,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
