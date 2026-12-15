//! Where a slice is, worked out from what exists rather than from a field somebody
//! remembers to set.
//!
//! §12.4 gives a slice seven states, and every one of them is a fact about artifacts:
//! a spec file, a run record, a decision with an order, a merge, a measurement. So the
//! phase is **derived**, and the only way to move a slice is to produce the artifact the
//! next state means. That is what stops the tree from becoming a diagram with a status
//! column somebody edits.
//!
//! ```text
//!   proposed ──▶ shaped ──▶ in hand ──▶ in review ──▶ landed ──▶ measured ──▶ retired
//!    tree        spec        run         decision       merge      pass signal   tree
//! ```
//!
//! Two arrows are gates rather than steps. **In review** needs a decision that carries
//! an order — a verdict with nothing following from it has not been handed to anybody.
//! **Measured** needs the pass signal read; a slice that landed is not yet a slice that
//! answered its bet.

use std::path::Path;

use facty_model::ost::{Experiment, OstTree, SolutionStatus};

use crate::review::ReviewStore;
use crate::run::RunStore;
use crate::spec;

/// The seven states of a slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// In the tree, with nothing said about how it would be built.
    Proposed,
    /// A spec exists: somebody has turned the hypothesis into work.
    Shaped,
    /// A run exists for it — a worktree, an agent, an attempt.
    InHand,
    /// A decision on its pull request, and that decision carries an order.
    InReview,
    /// Merged. The work is in the trunk; the bet is still open.
    Landed,
    /// The pass signal was read. The bet has an answer, which is the point of it.
    Measured,
    /// The tree closed it. Kept, because a verdict that relied on it must explain itself.
    Retired,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Proposed => "proposed",
            Phase::Shaped => "shaped",
            Phase::InHand => "in hand",
            Phase::InReview => "in review",
            Phase::Landed => "landed",
            Phase::Measured => "measured",
            Phase::Retired => "retired",
        }
    }

    /// Whether this slice is somebody's work right now: in hand or under review. The
    /// question an operator opens the tree to answer.
    pub fn in_hand(self) -> bool {
        matches!(self, Phase::InHand | Phase::InReview)
    }

    /// Whether it is waiting — on a person, or on the measurement.
    pub fn waiting(self) -> bool {
        matches!(self, Phase::Proposed | Phase::Shaped | Phase::Landed)
    }
}

/// Where one slice is, from the artifacts a checkout holds.
///
/// The order of the checks is the lifecycle read backwards: the furthest state that is
/// also true wins, because a slice that has been measured has also, historically, been
/// shaped and run.
pub fn of(root: &Path, tree: &OstTree, experiment: &Experiment) -> Phase {
    if retired(tree, experiment) {
        return Phase::Retired;
    }
    if experiment.outcome.is_some() {
        return Phase::Measured;
    }
    if experiment.landed_at.is_some() {
        return Phase::Landed;
    }
    if in_review(root, &experiment.id) {
        return Phase::InReview;
    }
    if in_hand(root, &experiment.id) {
        return Phase::InHand;
    }
    if shaped(root, experiment) {
        return Phase::Shaped;
    }
    Phase::Proposed
}

/// A slice whose bet the tree has abandoned is retired whatever else is true.
///
/// `abandoned` is the tree's word for a bet that is no longer being tested. The slice
/// stays: a verdict that relied on it still has to explain itself.
fn retired(tree: &OstTree, experiment: &Experiment) -> bool {
    tree.solutions
        .iter()
        .find(|solution| solution.id == experiment.solution)
        .is_some_and(|solution| solution.status == SolutionStatus::Abandoned)
}

/// A decision on this slice's pull request, with an order following from it.
///
/// The order is the gate: a verdict is a document, and one that concludes nothing has
/// not reached a reviewer. A record re-gated before the order existed is still `shaped`
/// or `in hand`, which is the honest reading.
fn in_review(root: &Path, experiment: &str) -> bool {
    let Ok(records) = ReviewStore::open(root).list() else {
        return false;
    };
    records
        .iter()
        .filter(|record| record.experiment.as_deref() == Some(experiment))
        .any(|record| !record.decision.order.is_empty())
}

/// A run exists: one happening now, or one that finished and left a record.
fn in_hand(root: &Path, experiment: &str) -> bool {
    if crate::run::running(root, experiment).is_some() {
        return true;
    }
    RunStore::open(root)
        .latest(experiment)
        .ok()
        .flatten()
        .is_some()
}

/// A spec exists, in the tree or on disk — either is somebody having shaped it.
fn shaped(root: &Path, experiment: &Experiment) -> bool {
    experiment.spec.is_some() || spec::path_for(root, &experiment.id).exists()
}

/// The tree, told as phases: how many slices are where.
///
/// This is the summary an operator reads first, and it is the exit criterion of the
/// stage it belongs to: what is in hand, and what is waiting.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Story {
    /// Every slice with the phase it is in, in tree order.
    pub slices: Vec<(String, Phase)>,
}

impl Story {
    pub fn of(root: &Path, tree: &OstTree) -> Story {
        Story {
            slices: tree
                .experiments
                .iter()
                .map(|experiment| (experiment.id.clone(), of(root, tree, experiment)))
                .collect(),
        }
    }

    pub fn in_hand(&self) -> usize {
        self.slices
            .iter()
            .filter(|(_, phase)| phase.in_hand())
            .count()
    }

    pub fn waiting(&self) -> usize {
        self.slices
            .iter()
            .filter(|(_, phase)| phase.waiting())
            .count()
    }

    /// One sentence a person reads before the tree itself.
    pub fn headline(&self) -> String {
        match self.slices.is_empty() {
            true => "No slices yet: the tree holds no experiment to work.".to_string(),
            false => format!(
                "{} slice(s): {} in hand, {} waiting, {} settled",
                self.slices.len(),
                self.in_hand(),
                self.waiting(),
                self.slices
                    .iter()
                    .filter(|(_, phase)| matches!(phase, Phase::Measured | Phase::Retired))
                    .count()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_model::ost::{ExperimentStatus, Mode, Outcome, PassSignal, Stage, Threshold};
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-phase-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tree_with(status: SolutionStatus) -> OstTree {
        let mut tree = OstTree::default();
        tree.goal.statement = "ship it".into();
        tree.opportunities.push(facty_model::ost::Opportunity {
            id: "OPP-1".into(),
            statement: "nobody can tell".into(),
            parent: None,
            status: facty_model::ost::OpportunityStatus::Supported,
            evidence: Vec::new(),
        });
        tree.solutions.push(facty_model::ost::Solution {
            id: "SOL-1".into(),
            opportunity: "OPP-1".into(),
            statement: "a gate".into(),
            bet: None,
            status,
            evidence: Vec::new(),
        });
        tree
    }

    fn experiment() -> Experiment {
        Experiment {
            id: "EXP-1".into(),
            solution: "SOL-1".into(),
            statement: "a slice".into(),
            journey: None,
            pass_signal: PassSignal {
                measure: "the gate passes it".into(),
                threshold: Threshold::Exactly("passes".into()),
                source: "a review".into(),
            },
            stage: Stage::Spike,
            mode: Mode::Converge,
            spec: None,
            status: ExperimentStatus::Planned,
            outcome: None,
            landed_at: None,
            evidence: Vec::new(),
        }
    }

    /// A slice in the tree with nothing said about how to build it is `proposed`, and
    /// nothing else is true of it.
    #[test]
    fn a_slice_with_no_artifact_is_proposed() {
        let root = scratch("proposed");
        let tree = tree_with(SolutionStatus::Proposed);
        assert_eq!(of(&root, &tree, &experiment()), Phase::Proposed);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A spec is what makes a slice `shaped`, whether the tree names it or the file is
    /// there.
    #[test]
    fn a_spec_makes_a_slice_shaped() {
        let root = scratch("shaped");
        let tree = tree_with(SolutionStatus::Proposed);
        let mut slice = experiment();
        slice.spec = Some("a spec".into());
        assert_eq!(of(&root, &tree, &slice), Phase::Shaped);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A merge without a measurement is `landed` and not `measured`: the bet is still
    /// open, which is the difference the lifecycle exists to show.
    #[test]
    fn a_merge_without_a_measurement_is_landed_not_measured() {
        let root = scratch("landed");
        let tree = tree_with(SolutionStatus::Proposed);
        let mut slice = experiment();
        slice.landed_at = Some("2026-12-15T06:00:00Z".into());
        assert_eq!(of(&root, &tree, &slice), Phase::Landed);
        assert!(Phase::Landed.waiting(), "it waits on the measurement");

        slice.outcome = Some(Outcome {
            at: "2026-12-16T06:00:00Z".into(),
            measured: "the gate passed it".into(),
            status: ExperimentStatus::Met,
            artifact: "a review".into(),
        });
        assert_eq!(of(&root, &tree, &slice), Phase::Measured);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The tree's own decision outranks the artifacts: a retired bet retires its slices.
    #[test]
    fn an_abandoned_bet_retires_its_slices() {
        let root = scratch("retired");
        let tree = tree_with(SolutionStatus::Abandoned);
        let mut slice = experiment();
        slice.outcome = Some(Outcome {
            at: "t".into(),
            measured: "done".into(),
            status: ExperimentStatus::Met,
            artifact: "a review".into(),
        });
        assert_eq!(of(&root, &tree, &slice), Phase::Retired);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The summary answers the operator's question without opening a pull request.
    #[test]
    fn the_story_says_what_is_in_hand_and_what_is_waiting() {
        let root = scratch("story");
        let mut tree = tree_with(SolutionStatus::Proposed);
        tree.experiments = vec![experiment(), {
            let mut second = experiment();
            second.id = "EXP-2".into();
            second.landed_at = Some("t".into());
            second
        }];
        let story = Story::of(&root, &tree);
        assert_eq!(story.slices.len(), 2);
        assert_eq!(story.in_hand(), 0);
        assert_eq!(story.waiting(), 2, "one proposed, one landed");
        assert!(story.headline().contains("2 slice(s)"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
