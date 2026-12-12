//! One ontology pack, as a row.
//!
//! `doc` holds the document the signed pack carries, verbatim. The identifying
//! columns are the ones a screen filters on; everything else stays in the
//! document, so a change to the ontology's shape is a change to the pack rather
//! than a migration here.

use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct Ontology {
    /// The pack id, as in `ontology-facty-dev`.
    pub id: String,
    pub version: String,
    /// The repository the conventions describe, as in `facty-dev/facty`.
    pub repo: String,
    pub signed_by: String,
    pub doc: serde_json::Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
