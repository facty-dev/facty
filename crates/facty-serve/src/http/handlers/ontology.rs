//! The ontology screen: what the gate believes about this repository.

use laravel::prelude::*;
use laravel::view::View;

use crate::models::Ontology;
use crate::ontology::{self, Pack, Page};

/// The seeded row, as the page reads it.
///
/// One row per pack by construction (`seeders/ontology.rs` replaces rather than
/// accumulates), so taking the first is the whole document. A database that
/// answers with nothing means a checkout nobody seeded, which the page says.
async fn data() -> laravel::Result<Page> {
    let rows = Ontology::query().get().await?;
    Ok(ontology::page(rows.into_iter().next().map(Pack::from)))
}

pub async fn show() -> laravel::Result<View> {
    Ok(view("ontology", data().await?))
}

pub async fn json() -> laravel::Result<Json<Page>> {
    Ok(Json(data().await?))
}
