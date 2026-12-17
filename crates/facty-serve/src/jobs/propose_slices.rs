//! Asking for slices, off the request thread.
//!
//! A model call takes as long as it takes, and the client is blocking on
//! purpose (ADR-0026: one client, `ureq`, no async runtime in the reasoning
//! path). So the page queues this, the worker runs it, and the draft lands in
//! `.facty/proposals/` where the page reads it back. The request returns in
//! milliseconds whatever the provider does.

use laravel::queue::{Queueable, job};

use crate::proposals;

/// Ask a solution's question once, and keep the answer as a draft.
///
/// The fields are plain data because a queued job is serialized until a worker
/// runs it: a path, a node id and the switch that says whether this question may
/// cost money. Nothing here can decide anything — accepting a slice stays a
/// person's form post.
#[derive(Queueable)]
pub struct ProposeSlices {
    pub root: String,
    pub solution: String,
    pub live: bool,
}

#[job(name = "strategy.propose-slices")]
impl ProposeSlices {
    async fn handle(self) -> laravel::Result<()> {
        let root = std::path::PathBuf::from(self.root);
        let solution = self.solution;
        let live = self.live;
        // The blocking client belongs on a blocking thread: on the async pool it
        // would stall every other request sharing it for the length of a call.
        let (asked_root, asked_solution) = (root.clone(), solution.clone());
        let asked = laravel::task::spawn_blocking(move || proposals::ask(&asked_root, &asked_solution, live))
            .await
            .map_err(|error| laravel::abort_with(500, format!("the proposal worker did not finish: {error}")))?;
        if let Err(error) = asked {
            // A queued failure is seen by nobody: keep it beside the draft it did
            // not become, and let the page say what happened.
            if let Err(bad) = proposals::write_failure(&root, &solution, &error) {
                tracing::warn!(%bad, "the failed question could not be recorded");
            }
            return Err(laravel::abort_with(502, format!("no draft was made: {error}")));
        }
        Ok(())
    }
}
