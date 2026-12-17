//! The admin panel, at `/admin`.
//!
//! The dashboard has two surfaces and they answer different questions. The
//! server-rendered pages ask "what is waiting on me" — the queue, the strategy
//! tree, the reviews, the ontology — and each one is shaped around a person's
//! next step. The panel is the other view of the same records: tables a person
//! filters and sorts, one record at a time, drawn from the resource
//! declarations in [`resources`]. Halogen, the admin-panel framework for Laravel
//! Rust and Laravel Go, is the machinery; the declarations are this repository's
//! ([ADR-0023](../../../docs/adr/0023-web-stack-laravel-rust-templates.md)).
//!
//! Three rules keep the panel from becoming a second write path:
//!
//! - **The tree is the record.** Every table here is a projection of
//!   `strategy/tree.json`, and a save is a tree operation, not a row update:
//!   [`writes::restate`] calls the same function the Strategy page and the CLI
//!   call, and a refusal is the tree's own sentence. ADR-0025's rule holds
//!   unchanged — nothing writes a projection row by hand.
//! - **The panel never asks a model anything.** Every page reads artifacts the
//!   engine already committed.
//! - **The renderer ships with the binary.** `halogen-react` embeds its built
//!   bundle, so a panel needs no Node process and the container has no runtime
//!   egress to a frontend CDN (ADR-0011).
//!
//! The Go edition of this panel, on the spike's branch, is the same shape: a
//! panel registered with an access rule, five resources over the OST, and
//! writes routed to the tree's operations rather than to a projection row.

mod access;
pub mod resources;
mod writes;

pub use access::AdminPolicy;

use halogen::Panel;

use crate::models::User;

/// The panel, mounted at `/admin` beside the server-rendered pages.
///
/// One panel and one user model — the dashboard's own — so admission is a single
/// rule in [`AdminPolicy`] and every resource inherits it.
pub fn panel() -> Panel<User> {
    Panel::new(AdminPolicy::view_panel)
        .renderer::<halogen_react::React>()
        // The panel's front door is the tree's own list, not a dashboard: the
        // panel has no widgets to show, and a panel with no dashboard draws
        // `Halogen/Dashboard` with no props — a page the renderer has nothing to
        // put on, which reads as a hang after signing in.
        .home_url("/admin/problems")
        // The panel is served over plain HTTP on a workspace's address, and a
        // browser encrypts history only in a secure context — HTTPS or
        // `localhost`. With encryption on, every client-side visit stops at the
        // history write: the page never changes and no error appears. The crate
        // documents this switch for exactly that case.
        .without_history_encryption()
        .resource::<resources::OutcomeResource>()
        .resource::<resources::ProblemResource>()
        .resource::<resources::SolutionResource>()
        .resource::<resources::SliceResource>()
        .resource::<resources::EvidenceResource>()
}
