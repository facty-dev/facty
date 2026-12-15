//! The intent tree's contract: what a checkout with no tree says, and that a
//! written tree reads back as the document it was.

use std::path::PathBuf;

use facty_model::ost::{
    Evidence, EvidenceKind, Experiment, ExperimentStatus, Goal, GoalStatus, Opportunity,
    OpportunityStatus, OstTree, PassSignal, Solution, SolutionStatus, Threshold,
};
use facty_store::StoreError;
use facty_store::strategy::StrategyStore;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-strategy-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn tree() -> OstTree {
    OstTree {
        goal: Goal {
            id: "GOAL-1".into(),
            statement: "every merge names the experiment it serves".into(),
            measure: Some("share of merges with an experiment".into()),
            horizon: Some("2027-Q1".into()),
            status: GoalStatus::Active,
            evidence: vec![Evidence {
                kind: EvidenceKind::Document,
                reference: "docs/discovery/ost.md".into(),
                note: None,
                confidence: 1.0,
            }],
        },
        opportunities: vec![Opportunity {
            id: "OPP-1".into(),
            parent: None,
            statement: "a merge is judged in isolation".into(),
            status: OpportunityStatus::Supported,
            evidence: vec![Evidence {
                kind: EvidenceKind::PullRequest,
                reference: "facty-dev/facty#42".into(),
                note: None,
                confidence: 0.9,
            }],
        }],
        solutions: vec![Solution {
            id: "SOL-1".into(),
            opportunity: "OPP-1".into(),
            statement: "carry the experiment on the decision record".into(),
            bet: Some("a decision that names its experiment is reviewable later".into()),
            status: SolutionStatus::Testing,
            evidence: Vec::new(),
        }],
        experiments: vec![Experiment {
            id: "EXP-1".into(),
            solution: "SOL-1".into(),
            statement: "two runs over the same tree agree".into(),
            journey: Some("open a review, see which experiment it serves".into()),
            pass_signal: PassSignal {
                measure: "replay divergence".into(),
                threshold: Threshold::AtMost(0.0),
                source: "the replay test".into(),
            },
            stage: facty_model::ost::Stage::Spike,
            mode: facty_model::ost::Mode::Diverge,
            spec: None,
            status: ExperimentStatus::Planned,
            outcome: None,
            landed_at: None,
            evidence: Vec::new(),
        }],
    }
}

#[test]
fn a_repository_without_a_tree_says_so_rather_than_inventing_one() {
    let root = scratch("absent");
    let store = StrategyStore::open(&root);

    assert_eq!(store.load().expect("load"), None);
    assert!(!store.path().exists());
}

#[test]
fn a_written_tree_reads_back_as_the_document_it_was() {
    let root = scratch("roundtrip");
    let store = StrategyStore::open(&root);
    let written = tree();

    let path = store.save(&written).expect("save");
    assert_eq!(path, root.join("strategy/tree.json"));

    let read = store.load().expect("load").expect("a tree");
    assert_eq!(read, written);

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"@type\": \"OpportunitySolutionTree\""));
    assert!(text.contains("\"@type\": \"Experiment\""));
    assert!(
        text.ends_with('\n'),
        "a committed artifact ends with a newline"
    );
}

#[test]
fn a_tree_that_will_not_parse_is_an_error_not_an_empty_tree() {
    let root = scratch("broken");
    let store = StrategyStore::open(&root);
    std::fs::create_dir_all(root.join("strategy")).unwrap();
    std::fs::write(store.path(), "{ \"goal\": ").unwrap();

    assert!(matches!(store.load(), Err(StoreError::Json { .. })));
}
