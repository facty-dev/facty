//! Who may open the panel.

use laravel::auth::policy;
use laravel::config::app::Environment;

use crate::models::User;

/// The rule the panel's front door applies.
pub struct AdminPolicy;

/// Admits a verified account while the application runs on a developer's
/// machine or in the test suite, and nobody in production.
///
/// The panel reads the intent tree and can restate a node in it, and this
/// checkout has one operator and no team tier yet. The Go edition of the panel
/// answers the same question with `everyone` — admission is the whole of its
/// policy — which is the right rule for a panel on one machine and the wrong one
/// for an installed dashboard. So this rule fails closed instead: a deployment
/// with no roles admits nobody, and widening it is a person's edit here. The
/// environment is the one fact it can stand on until roles exist.
#[policy]
impl AdminPolicy {
    pub fn view_panel(user: &User) -> bool {
        matches!(laravel::config().app.env, Environment::Local | Environment::Testing)
            && user.email_verified_at.is_some()
    }
}
