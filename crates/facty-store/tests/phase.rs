//! A slice walked through every state, which is the exit criterion of stage 10.
//!
//! §12.4 says each arrow is a state a person can see on the tree without opening
//! anything, and that two of them are gates rather than steps: *in review* needs a
//! decision with an order, and *measured* needs the pass signal read. This walks one
//! slice through all seven and asserts each one, including the two gates at the moment
//! they refuse to advance.

use std::path::{Path, PathBuf};

use facty_gate::judgment::{DispositionPolicy, OrderElement};
use facty_gate::{Check, Decision};
use facty_model::ost::{
    Experiment, ExperimentStatus, Goal, GoalStatus, Mode, Opportunity, OpportunityStatus, OstTree,
    Outcome, PassSignal, Solution, SolutionStatus, Stage, Threshold,
};
use facty_store::phase::{self, Phase, Story};
use facty_store::review::{ReviewRecord, ReviewStore};
use facty_store::run::{RunRecord, RunStore};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-lifecycle-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn tree() -> OstTree {
    OstTree {
        goal: Goal {
            id: "GOAL-1".into(),
            statement: "a maintainer trusts merges they did not read".into(),
            measure: None,
            horizon: None,
            status: GoalStatus::Active,
            evidence: Vec::new(),
        },
        opportunities: vec![Opportunity {
            id: "OPP-1".into(),
            statement: "the gate cannot be trusted".into(),
            parent: None,
            status: OpportunityStatus::Supported,
            evidence: Vec::new(),
        }],
        solutions: vec![Solution {
            id: "SOL-1".into(),
            opportunity: "OPP-1".into(),
            statement: "a gate that explains itself".into(),
            bet: None,
            status: SolutionStatus::Proposed,
            evidence: Vec::new(),
        }],
        experiments: vec![Experiment {
            id: "EXP-1".into(),
            solution: "SOL-1".into(),
            statement: "a slice walked through every state".into(),
            journey: Some("open the tree and read where it is".into()),
            pass_signal: PassSignal {
                measure: "blocked verdicts on the pull request that lands it".into(),
                threshold: Threshold::AtMost(0.0),
                source: "the review record".into(),
            },
            stage: Stage::ProofOfConcept,
            mode: Mode::Converge,
            spec: None,
            status: ExperimentStatus::Planned,
            outcome: None,
            landed_at: None,
            evidence: Vec::new(),
        }],
    }
}

fn slice(tree: &OstTree) -> &Experiment {
    &tree.experiments[0]
}

/// A decision with an order, which is what `in review` requires.
fn decided() -> Decision {
    let mut decision = Decision {
        checks: vec![Check {
            rule: "hollow-test".into(),
            fired: false,
            detail: "2 assertion call(s)".into(),
            evaluated: true,
        }],
        ..Default::default()
    };
    decision.fill_sections(&DispositionPolicy::default(), Default::default());
    decision.order = vec![OrderElement {
        verb: "comment".into(),
        target: "demo/demo#1".into(),
        reason: "no claim fired".into(),
        licence: "pack:review-gate".into(),
        idempotency_key: "k".into(),
        ..Default::default()
    }];
    decision
}

fn reviewed(root: &Path, decision: Decision) {
    ReviewStore::open(root)
        .save(
            &ReviewRecord {
                repo: "demo/demo".into(),
                number: 1,
                head: Some("a1b2c3d".into()),
                experiment: Some("EXP-1".into()),
                at: "2026-12-15T06:00:00Z".into(),
                decision,
            },
            None,
        )
        .expect("record the decision");
}

/// The seven states, in order, each produced by the artifact the lifecycle means — and
/// the two gates refusing to advance before their artifact exists.
#[test]
fn a_slice_walks_through_every_state_and_the_gates_hold() {
    let root = scratch("walk");
    let mut tree = tree();
    assert_eq!(
        phase::of(&root, &tree, slice(&tree)),
        Phase::Proposed,
        "in the tree with nothing said about how to build it"
    );

    // shaped: a spec exists
    std::fs::create_dir_all(root.join("strategy/specs")).expect("mkdir");
    std::fs::write(root.join("strategy/specs/EXP-1.md"), "# the spec\n").expect("spec");
    assert_eq!(phase::of(&root, &tree, slice(&tree)), Phase::Shaped);

    // in hand: a run happened
    RunStore::open(&root)
        .save(&RunRecord {
            experiment: "EXP-1".into(),
            branch: "facty/EXP-1".into(),
            worktree: "a worktree".into(),
            attempts: 1,
            green: true,
            stalled: false,
            committed: Some("a1b2c3d".into()),
            last_output: Vec::new(),
            at: "2026-12-15T07:00:00Z".into(),
        })
        .expect("record the run");
    assert_eq!(phase::of(&root, &tree, slice(&tree)), Phase::InHand);

    // The gate: a decision with no order has not reached a reviewer.
    let mut bare = decided();
    bare.order.clear();
    reviewed(&root, bare);
    assert_eq!(
        phase::of(&root, &tree, slice(&tree)),
        Phase::InHand,
        "a verdict that concludes nothing has not reached a reviewer"
    );

    // in review: the same decision, with an order
    reviewed(&root, decided());
    assert_eq!(phase::of(&root, &tree, slice(&tree)), Phase::InReview);

    // landed: somebody merged it
    tree.experiments[0].landed_at = Some("2026-12-15T08:00:00Z".into());
    assert_eq!(phase::of(&root, &tree, slice(&tree)), Phase::Landed);

    // measured: the pass signal read
    tree.experiments[0].outcome = Some(Outcome {
        at: "2026-12-16T08:00:00Z".into(),
        measured: "0 blocked verdicts on the pull request that landed it".into(),
        status: ExperimentStatus::Met,
        artifact: "the review record".into(),
    });
    assert_eq!(phase::of(&root, &tree, slice(&tree)), Phase::Measured);

    // retired: the tree closed the bet
    tree.solutions[0].status = SolutionStatus::Abandoned;
    assert_eq!(phase::of(&root, &tree, slice(&tree)), Phase::Retired);
    let _ = std::fs::remove_dir_all(&root);
}

/// The exit's other half: a person reads the tree and knows what is in hand and what is
/// waiting, without opening anything.
#[test]
fn the_tree_says_what_is_in_hand_and_what_is_waiting() {
    let root = scratch("story");
    let mut tree = tree();
    // one more slice, this one finished, so the summary has something to count
    let mut second = tree.experiments[0].clone();
    second.id = "EXP-2".into();
    second.landed_at = Some("2026-12-15T08:00:00Z".into());
    tree.experiments.push(second);

    std::fs::create_dir_all(root.join("strategy/specs")).expect("mkdir");
    std::fs::write(root.join("strategy/specs/EXP-1.md"), "# the spec\n").expect("spec");

    let story = Story::of(&root, &tree);
    assert_eq!(story.slices.len(), 2);
    assert_eq!(
        story.slices[0],
        ("EXP-1".to_string(), Phase::Shaped),
        "shaped is waiting, not in hand"
    );
    assert_eq!(story.slices[1], ("EXP-2".to_string(), Phase::Landed));
    assert_eq!(story.in_hand(), 0);
    assert_eq!(story.waiting(), 2);
    let headline = story.headline();
    assert!(headline.contains("2 slice(s)"), "{headline}");
    assert!(headline.contains("0 in hand"), "{headline}");
    assert!(headline.contains("2 waiting"), "{headline}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A decision recorded for a *different* slice says nothing about this one.
#[test]
fn a_decision_for_another_slice_does_not_move_this_one() {
    let root = scratch("other");
    let tree = tree();
    let mut decision = decided();
    decision.order.clear();
    decision.authorities.clear();
    ReviewStore::open(&root)
        .save(
            &ReviewRecord {
                repo: "demo/demo".into(),
                number: 2,
                head: None,
                experiment: Some("EXP-9".into()),
                at: "2026-12-15T06:00:00Z".into(),
                decision,
            },
            None,
        )
        .expect("save");
    assert_eq!(phase::of(&root, &tree, slice(&tree)), Phase::Proposed);
    let _ = std::fs::remove_dir_all(&root);
}
