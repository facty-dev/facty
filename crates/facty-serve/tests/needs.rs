//! The front door: a queue of work only a person can do, read from records.

use laravel::testing::prelude::*;

use app::needs;
use facty_gate::{Check, Decision};
use facty_model::ost::{
    Experiment, ExperimentStatus, Goal, GoalStatus, Mode, Opportunity, OpportunityStatus, OstTree, PassSignal,
    Solution, SolutionStatus, Stage, Threshold,
};
use facty_store::review::{ReviewRecord, ReviewStore};
use facty_store::run::{RunRecord, RunStore};
use facty_store::strategy::StrategyStore;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-serve-needs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn decision(verdict: &str) -> Decision {
    Decision {
        verdict: verdict.into(),
        reasons: Vec::new(),
        summary: "Blocked: the pull request's tests assert nothing.".into(),
        checks: vec![Check {
            rule: "hollow-test".into(),
            fired: true,
            detail: String::new(),
            evaluated: true,
        }],
        trace: Vec::new(),
        calls: 1,
        tokens: 100,
        explanations: Vec::new(),
        ..Default::default()
    }
}

fn judge(root: &std::path::Path, number: u64, verdict: &str, at: &str, experiment: Option<&str>) {
    ReviewStore::open(root)
        .save(
            &ReviewRecord {
                repo: "facty-dev/facty".into(),
                number,
                head: Some("a1b2c3d4e5".into()),
                experiment: experiment.map(str::to_string),
                at: at.into(),
                decision: decision(verdict),
            },
            None,
        )
        .expect("seed review");
}

fn slice(id: &str, statement: &str) -> Experiment {
    Experiment {
        id: id.into(),
        solution: "SOL-1".into(),
        statement: statement.into(),
        journey: None,
        pass_signal: PassSignal {
            measure: "false rejections".into(),
            threshold: Threshold::AtMost(0.0),
            source: "calibration report".into(),
        },
        stage: Stage::Spike,
        mode: Mode::Diverge,
        spec: None,
        status: ExperimentStatus::Running,
        outcome: None,
        landed_at: None,
        evidence: Vec::new(),
    }
}

fn tree() -> OstTree {
    OstTree {
        goal: Goal {
            id: "GOAL-1".into(),
            statement: "a maintainer trusts the merges they did not read".into(),
            measure: Some("human attention per merge".into()),
            horizon: None,
            status: GoalStatus::Active,
            evidence: Vec::new(),
        },
        opportunities: vec![Opportunity {
            id: "OPP-1".into(),
            parent: None,
            statement: "supervising the agents is a full-time job".into(),
            status: OpportunityStatus::Unproven,
            evidence: Vec::new(),
        }],
        solutions: vec![Solution {
            id: "SOL-1".into(),
            opportunity: "OPP-1".into(),
            statement: "the dashboard is a queue".into(),
            bet: None,
            status: SolutionStatus::Testing,
            evidence: Vec::new(),
        }],
        experiments: vec![
            slice("EXP-1", "a stalled run reads as stopped"),
            slice("EXP-2", "a slice with no pull request is visible"),
        ],
    }
}

#[laravel::test]
async fn the_front_door_asks_three_questions(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see("What needs you now")
        .assert_see("Verdicts waiting on you")
        .assert_see("Slices whose attempt stopped")
        .assert_see("Work to start");
}

#[laravel::test]
async fn the_front_door_does_not_list_the_catalog(app: Application) {
    // The catalog moved to /bundles; if it came back the queue would be one of
    // two things on a page that exists to answer a single question.
    app.get("/").await.assert_ok().assert_dont_see("Signed bundles");
    app.get("/bundles").await.assert_ok().assert_see("Signed bundles");
}

#[test]
fn a_verdict_waiting_on_a_person_is_queued_and_a_ready_one_is_not() {
    let root = scratch("verdicts");
    judge(&root, 1, "blocked", "2026-12-11T09:00:00Z", None);
    judge(&root, 2, "ready", "2026-12-11T10:00:00Z", None);
    judge(&root, 3, "unproven", "2026-12-11T11:00:00Z", None);

    let queue = needs::queue(&root);
    let numbers: Vec<u64> = queue.verdicts.iter().map(|row| row.number).collect();

    assert_eq!(numbers, vec![3, 1], "newest first, ready left out");
    assert_eq!(queue.settled.verdicts, 3);
    assert_eq!(queue.settled.ready, 1);
}

#[test]
fn a_pull_request_judged_again_appears_once_with_its_newest_verdict() {
    let root = scratch("rejudged");
    judge(&root, 9, "blocked", "2026-12-11T09:00:00Z", None);
    judge(&root, 9, "unproven", "2026-12-11T12:00:00Z", None);

    let queue = needs::queue(&root);

    assert_eq!(queue.verdicts.len(), 1, "one row per pull request");
    assert_eq!(queue.verdicts[0].verdict, "unproven");
}

#[test]
fn a_slice_whose_attempt_stopped_is_separated_from_one_nobody_tried() {
    let root = scratch("stalled");
    StrategyStore::open(&root).save(&tree()).expect("tree");
    RunStore::open(&root)
        .save(&RunRecord {
            experiment: "EXP-1".into(),
            branch: "facty/EXP-1".into(),
            worktree: "/tmp/wt".into(),
            attempts: 3,
            green: false,
            stalled: true,
            committed: None,
            last_output: vec!["test_dashboard.py::test_queue FAILED".into()],
            at: "2026-12-11T10:00:00Z".into(),
        })
        .expect("run");

    let queue = needs::queue(&root);

    assert_eq!(
        queue.stopped.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec!["EXP-1"]
    );
    assert_eq!(queue.stopped[0].tone, "warn", "stalled is not the same as red");
    assert!(
        queue.unclaimed.iter().any(|s| s.id == "EXP-2"),
        "the slice nobody tried is offered as work to start"
    );
}

#[test]
fn a_slice_a_pull_request_names_is_not_offered_as_work_to_start() {
    let root = scratch("claimed");
    StrategyStore::open(&root).save(&tree()).expect("tree");
    judge(&root, 4, "blocked", "2026-12-11T09:00:00Z", Some("EXP-1"));

    let queue = needs::queue(&root);
    let unclaimed: Vec<&str> = queue.unclaimed.iter().map(|s| s.id.as_str()).collect();

    assert!(!unclaimed.contains(&"EXP-1"), "a claimed slice is not work to start");
    assert!(unclaimed.contains(&"EXP-2"));
}
#[test]
fn a_checkout_with_no_records_says_nothing_is_waiting_rather_than_failing() {
    let root = scratch("empty");

    let queue = needs::queue(&root);

    assert!(queue.verdicts.is_empty());
    assert!(queue.stopped.is_empty());
    assert_eq!(queue.settled.slices, 0);
    assert!(
        queue.problem.is_some(),
        "a missing tree is named, not shown as a clean queue"
    );
}
