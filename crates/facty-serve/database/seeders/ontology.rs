//! Seeding the ontology a checkout is judged by, from its signed pack.
//!
//! A contributor who clones this repository gets the conventions as an artifact
//! under `bundles/ontology-facty-dev`, not as a row somebody typed. This reads
//! that pack, verifies it, and writes the row a screen can query — so the
//! database cannot hold conventions the signature did not cover.
//!
//! A checkout without the pack seeds nothing: a target repository has no reason
//! to carry facty's own ontology, and inventing an empty row would read as one.

use laravel::db::seeder;
use laravel::db::{self, col};
use laravel::model::create;

use crate::models::Ontology;

use super::PACK;

#[seeder(without_events)]
pub async fn ontologies() -> laravel::Result<()> {
    let root = crate::root::configured().map_err(|e| laravel::Error::msg(e.to_string()))?;
    seed_from(&root).await
}

/// The seeder's body, taking the checkout it reads. Split out so a test can seed
/// a known pack without an application context deciding which repository to read.
pub async fn seed_from(root: &std::path::Path) -> laravel::Result<()> {
    let dir = root.join("bundles").join(PACK);
    if !dir.exists() {
        return Ok(());
    }

    // Loading is the verification: fingerprint, every content hash, and the
    // Ed25519 signature. A pack that fails any of them seeds nothing.
    let bundle =
        facty_bundle::Bundle::load(&dir).map_err(|e| laravel::Error::msg(format!("{}: {e}", dir.display())))?;
    let doc = bundle
        .docs
        .iter()
        .find(|doc| doc["@type"] == "Ontology")
        .ok_or_else(|| laravel::Error::msg(format!("{PACK} carries no ontology document")))?;
    let onto: facty_gate::Ontology = serde_json::from_value(doc.clone())
        .map_err(|e| laravel::Error::msg(format!("the ontology document does not parse: {e}")))?;

    // Replace rather than accumulate: one row per pack, so re-seeding after a
    // signature cannot leave the previous conventions behind.
    db::table("ontologies").filter(col("id").eq(PACK)).delete().await?;

    create!(Ontology {
        id: PACK,
        version: &bundle.manifest.version,
        repo: &onto.repo,
        signed_by: &bundle.manifest.fingerprint,
        doc: doc.clone(),
    })
    .await?;

    Ok(())
}
