//! What the panel may change, and the one rule every change follows.
//!
//! The rows the panel lists are a projection of `strategy/tree.json`, so a
//! panel save is not a row write: it is the tree operation that owns the field,
//! called through the same function the Strategy page and the CLI call, and it
//! is refused in the tree's own words when the tree says no. That is what keeps
//! a browser from editing a node a terminal would refuse, and it is why this
//! module holds one function rather than a write path of its own.

use crate::root;
use crate::strategy_actions;

/// Change a node's wording, through the operation that owns it.
///
/// `OstTree::restate` is the only edit the tree allows on a node that already
/// exists: it changes the sentence and nothing a review record or another node
/// hangs off. A refusal — an empty sentence, a node that is not in the tree, the
/// outcome itself — travels back as the toast, so the person reads the tree's
/// reason rather than a panel's summary of it.
pub fn restate(node: &str, statement: &str) -> laravel::Result<()> {
    let root = root::configured().map_err(|error| laravel::abort_with(503, error.to_string()))?;
    strategy_actions::restate(&root, node, statement).map_err(|refusal| laravel::abort_with(422, refusal))?;
    Ok(())
}
