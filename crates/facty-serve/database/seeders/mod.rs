use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

pub mod ontology;

/// The ontology a checkout is judged by, as a signed pack. Named here so the
/// seeder and any test that points at it agree on one string.
pub const PACK: &str = "ontology-facty-dev";

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;

    // The conventions this checkout is judged by, from a pack whose signature is
    // checked on the way in. Absent in a target repository, which seeds nothing.
    ontology::ontologies().await?;

    Ok(())
}
