use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

pub mod ontology;

/// The ontology a checkout is judged by, as a signed pack. Named here so the
/// seeder and any test that points at it agree on one string.
pub const PACK: &str = "ontology-facty-dev";

/// The default seeder, written to run more than once.
///
/// The framework's skeleton fails on the second run: `create!` trips the unique
/// index on the test user's email, so a contributor who seeds twice meets an
/// error that has nothing to do with their work. `update_or_create` makes the
/// row a statement of what the seed wants rather than an event.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    User::update_or_create(
        User::email.eq("test@example.com"),
        create!(User {
            name: "Test User",
            email_verified_at: laravel::now(),
            password: "password",
            ..
        }),
    )
    .await?;

    // The conventions this checkout is judged by, from a pack whose signature is
    // checked on the way in. Absent in a target repository, which seeds nothing.
    ontology::ontologies().await?;

    Ok(())
}
