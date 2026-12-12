//! The Strategy screen's data: the tree, in the words a person reads.
//!
//! The rules this module enforces are PRD-008's, not its own.
//!
//! A node shows the status the evidence supports, and an opportunity with none
//! shows `unproven` — [`facty_model::ost::Opportunity::effective_status`] is the
//! only place that decides, so the screen cannot disagree with the artifact.
//!
//! Evidence is a link when it can be followed. A pull request that the gate has
//! reviewed links to its verdict card; one it has not is shown as unreviewed
//! rather than silently unlinked, because "we can see it" and "the gate looked
//! at it" are different claims.

use std::path::Path;

use facty_model::ost::{
    Evidence, EvidenceKind, Experiment, ExperimentStatus, Goal, GoalStatus, Opportunity, OpportunityStatus, OstTree,
    Solution, SolutionStatus,
};
use facty_store::review::{ReviewRecord, ReviewStore};
use facty_store::strategy::StrategyStore;
use serde::Serialize;

#[derive(Serialize)]
pub struct Strategy {
    /// False when this repository has not written a tree, or when the tree it
    /// wrote will not parse. The page still renders, and says which it is.
    pub present: bool,
    /// Why there is nothing to show, when there is nothing to show.
    pub problem: Option<String>,
    pub goal: Option<GoalView>,
    /// Opportunities in tree order, each carrying its own solutions.
    pub opportunities: Vec<OpportunityView>,
    /// Everything wrong with the tree, so the page can say what to fix rather
    /// than only what exists.
    pub problems: Vec<ProblemView>,
    pub counts: Counts,
    /// Every problem, as a flat list, so a form can offer them by name rather
    /// than asking a person to type an id.
    pub choices: Vec<Choice>,
    pub root: String,
}

#[derive(Serialize)]
pub struct Choice {
    pub id: String,
    pub label: String,
}

#[derive(Serialize)]
pub struct Counts {
    pub opportunities: usize,
    /// Opportunities with no evidence at all. The number worth moving.
    pub unproven: usize,
    pub solutions: usize,
    pub experiments: usize,
    pub missed: usize,
}

#[derive(Serialize)]
pub struct GoalView {
    pub id: String,
    pub statement: String,
    pub status: String,
    pub tone: &'static str,
    pub measure: Option<String>,
    pub horizon: Option<String>,
    pub evidence: Vec<EvidenceView>,
}

#[derive(Serialize)]
pub struct OpportunityView {
    pub id: String,
    pub statement: String,
    pub status: String,
    pub tone: &'static str,
    pub unproven: bool,
    pub evidence: Vec<EvidenceView>,
    /// Sub-opportunities, nested so the page can group them inside their
    /// parent instead of indenting a sibling list and hoping it reads as one.
    pub children: Vec<OpportunityView>,
    pub solutions: Vec<SolutionView>,
}

#[derive(Serialize)]
pub struct SolutionView {
    pub id: String,
    pub statement: String,
    pub bet: Option<String>,
    pub status: String,
    pub tone: &'static str,
    pub evidence: Vec<EvidenceView>,
    pub experiments: Vec<ExperimentView>,
}

#[derive(Serialize)]
pub struct ExperimentView {
    pub id: String,
    pub statement: String,
    pub journey: Option<String>,
    pub status: String,
    pub tone: &'static str,
    /// The measure, the threshold and where the value is read from, in one
    /// sentence a person can check.
    pub signal: String,
    pub source: String,
    pub spec: Option<String>,
    pub measured: Option<String>,
    /// The pull requests that named this experiment. Empty means nobody has
    /// claimed this slice yet, which is worth seeing.
    pub served_by: Vec<ServedBy>,
    /// The most recent attempt to build it. Absent means nobody has tried.
    pub last_run: Option<RunView>,
    pub evidence: Vec<EvidenceView>,
}

/// The last time somebody tried to build this slice.
#[derive(Serialize)]
pub struct RunView {
    pub outcome: String,
    pub tone: &'static str,
    pub attempts: usize,
    pub branch: String,
    pub committed: Option<String>,
    pub at: String,
    /// The last few lines the tests printed, for a run that did not pass.
    pub tail: Vec<String>,
}

/// One pull request that says it serves a slice.
#[derive(Serialize)]
pub struct ServedBy {
    pub repo: String,
    pub number: u64,
    pub verdict: String,
    pub tone: &'static str,
    pub href: String,
}

#[derive(Serialize)]
pub struct EvidenceView {
    /// The kind, in words.
    pub kind: String,
    pub reference: String,
    pub note: Option<String>,
    /// Where the evidence can be followed, when it can.
    pub href: Option<String>,
}

#[derive(Serialize)]
pub struct ProblemView {
    pub node: String,
    pub detail: String,
}

/// The screen's data. A missing or unreadable tree is reported rather than
/// returned as an error: "nobody has written one" is a state of the repository,
/// not a failure of the request.
pub fn page(root: &Path) -> Strategy {
    let loaded = StrategyStore::open(root).load();
    let (tree, problem) = match loaded {
        Ok(Some(tree)) => (tree, None),
        Ok(None) => (
            OstTree::default(),
            Some(format!(
                "This repository has no strategy tree yet. Write {} to state the outcome it serves.",
                facty_store::strategy::STRATEGY
            )),
        ),
        Err(error) => (OstTree::default(), Some(error.to_string())),
    };
    let mut page = view(&tree, &ReviewStore::open(root), root);
    page.present = problem.is_none();
    page.problem = problem;
    page
}

/// The page when there is no repository to read at all: the root could not be
/// resolved, so the reason is the whole story.
pub fn unavailable(problem: String) -> Strategy {
    let root = Path::new("");
    let mut page = view(&OstTree::default(), &ReviewStore::open(root), root);
    page.present = false;
    page.problem = Some(problem);
    page
}

fn view(tree: &OstTree, reviews: &ReviewStore, root: &Path) -> Strategy {
    let records = reviews.list().unwrap_or_default();
    let runs = facty_store::run::RunStore::open(root).list().unwrap_or_default();
    let mut opportunities = subtree(tree, None, reviews, &records, &runs);

    // A solution whose opportunity does not exist would be invisible: the walk
    // is over opportunities. Show it under its own heading rather than losing
    // it, and let `problems` say what is wrong.
    let known: Vec<&str> = tree.opportunities.iter().map(|o| o.id.as_str()).collect();
    let orphans: Vec<SolutionView> = tree
        .solutions
        .iter()
        .filter(|s| !known.contains(&s.opportunity.as_str()))
        .map(|s| solution_view(s, tree, reviews, &records, &runs))
        .collect();
    if !orphans.is_empty() {
        opportunities.push(OpportunityView {
            id: String::new(),
            statement: "Solutions whose opportunity is not in the tree".into(),
            status: "unproven".into(),
            tone: "warn",
            unproven: false,
            evidence: Vec::new(),
            children: Vec::new(),
            solutions: orphans,
        });
    }

    let counts = Counts {
        opportunities: tree.opportunities.len(),
        unproven: tree.opportunities.iter().filter(|o| o.unproven()).count(),
        solutions: tree.solutions.len(),
        experiments: tree.experiments.len(),
        missed: tree
            .experiments
            .iter()
            .filter(|e| e.status == ExperimentStatus::Missed)
            .count(),
    };

    let choices = tree
        .ordered()
        .into_iter()
        .map(|(opportunity, depth)| Choice {
            id: opportunity.id.clone(),
            label: format!("{}{}  {}", "  ".repeat(depth), opportunity.id, opportunity.statement),
        })
        .collect();

    Strategy {
        present: true,
        problem: None,
        choices,
        goal: Some(goal_view(&tree.goal, reviews)),
        opportunities,
        problems: tree
            .problems()
            .into_iter()
            .map(|p| ProblemView {
                node: p.node,
                detail: p.detail,
            })
            .collect(),
        counts,
        root: root.display().to_string(),
    }
}

/// One level of the tree, with its descendants nested inside it.
fn subtree(
    tree: &OstTree,
    parent: Option<&str>,
    reviews: &ReviewStore,
    records: &[ReviewRecord],
    runs: &[facty_store::run::RunRecord],
) -> Vec<OpportunityView> {
    tree.opportunities
        .iter()
        .filter(|o| o.parent.as_deref() == parent)
        .map(|opportunity| {
            let mut view = opportunity_view(opportunity, reviews);
            view.children = subtree(tree, Some(&opportunity.id), reviews, records, runs);
            view.solutions = tree
                .solutions_for(&opportunity.id)
                .map(|solution| solution_view(solution, tree, reviews, records, runs))
                .collect();
            view
        })
        .collect()
}

fn goal_view(goal: &Goal, reviews: &ReviewStore) -> GoalView {
    GoalView {
        id: goal.id.clone(),
        statement: goal.statement.clone(),
        status: goal.status.as_str().to_string(),
        tone: match goal.status {
            GoalStatus::Active | GoalStatus::Met => "ok",
            GoalStatus::Paused => "warn",
            GoalStatus::Dropped => "mute",
        },
        measure: goal.measure.clone(),
        horizon: goal.horizon.clone(),
        evidence: evidence_views(&goal.evidence, reviews),
    }
}

fn opportunity_view(opportunity: &Opportunity, reviews: &ReviewStore) -> OpportunityView {
    let effective = opportunity.effective_status();
    OpportunityView {
        id: opportunity.id.clone(),
        statement: opportunity.statement.clone(),
        status: effective.as_str().to_string(),
        tone: match effective {
            OpportunityStatus::Unproven => "warn",
            OpportunityStatus::Supported | OpportunityStatus::Validated => "ok",
            OpportunityStatus::Retired => "mute",
        },
        unproven: opportunity.unproven(),
        evidence: evidence_views(&opportunity.evidence, reviews),
        children: Vec::new(),
        solutions: Vec::new(),
    }
}

fn solution_view(
    solution: &Solution,
    tree: &OstTree,
    reviews: &ReviewStore,
    records: &[ReviewRecord],
    runs: &[facty_store::run::RunRecord],
) -> SolutionView {
    SolutionView {
        id: solution.id.clone(),
        statement: solution.statement.clone(),
        bet: solution.bet.clone(),
        status: solution.status.as_str().to_string(),
        tone: match solution.status {
            SolutionStatus::Proposed => "warn",
            SolutionStatus::Testing | SolutionStatus::Adopted => "ok",
            SolutionStatus::Abandoned => "mute",
        },
        evidence: evidence_views(&solution.evidence, reviews),
        experiments: tree
            .experiments_for(&solution.id)
            .map(|experiment| experiment_view(experiment, records, runs))
            .collect(),
    }
}

fn experiment_view(
    experiment: &Experiment,
    records: &[ReviewRecord],
    runs: &[facty_store::run::RunRecord],
) -> ExperimentView {
    ExperimentView {
        id: experiment.id.clone(),
        statement: experiment.statement.clone(),
        journey: experiment.journey.clone(),
        status: experiment.status.as_str().to_string(),
        tone: match experiment.status {
            ExperimentStatus::Met => "ok",
            ExperimentStatus::Missed => "bad",
            ExperimentStatus::Running | ExperimentStatus::Inconclusive => "warn",
            ExperimentStatus::Planned => "mute",
        },
        signal: format!(
            "{} {}",
            experiment.pass_signal.threshold.wording(),
            experiment.pass_signal.measure
        ),
        source: experiment.pass_signal.source.clone(),
        spec: experiment.spec.clone(),
        served_by: served_by(experiment, records),
        last_run: runs
            .iter()
            .find(|run| run.experiment == experiment.id)
            .map(|run| RunView {
                outcome: run.outcome(),
                tone: match (run.green, run.stalled) {
                    (true, _) => "ok",
                    (false, true) => "warn",
                    (false, false) => "bad",
                },
                attempts: run.attempts,
                branch: run.branch.clone(),
                committed: run.short_commit().map(str::to_string),
                at: run.at.clone(),
                tail: run.last_output.iter().rev().take(6).rev().cloned().collect(),
            }),
        measured: experiment.outcome.as_ref().map(|outcome| outcome.measured.clone()),
        evidence: Vec::new(),
    }
}

/// The reviews that named this experiment, newest pull request first.
fn served_by(experiment: &Experiment, records: &[ReviewRecord]) -> Vec<ServedBy> {
    let mut serving: Vec<ServedBy> = records
        .iter()
        .filter(|record| record.experiment.as_deref() == Some(experiment.id.as_str()))
        .map(|record| ServedBy {
            repo: record.repo.clone(),
            number: record.number,
            verdict: record.decision.verdict.clone(),
            tone: match record.decision.verdict.as_str() {
                "ready" => "ok",
                "blocked" => "bad",
                _ => "warn",
            },
            href: format!("/reviews/{}/{}", record.key(), record.number),
        })
        .collect();
    serving.sort_by_key(|served| std::cmp::Reverse(served.number));
    serving
}

fn evidence_views(evidence: &[Evidence], reviews: &ReviewStore) -> Vec<EvidenceView> {
    evidence
        .iter()
        .map(|item| EvidenceView {
            kind: kind_word(item.kind),
            reference: item.reference.clone(),
            note: item.note.clone(),
            href: item.pull_request().and_then(|(repo, number)| {
                let key = facty_store::review::repo_key(&repo);
                // A link only where there is a verdict to land on: an
                // unlinked reference is honest about what has not been judged.
                reviews
                    .read_key(&key, number)
                    .is_ok()
                    .then(|| format!("/reviews/{key}/{number}"))
            }),
        })
        .collect()
}

fn kind_word(kind: EvidenceKind) -> String {
    match kind {
        EvidenceKind::Fact => "fact",
        EvidenceKind::PullRequest => "pull request",
        EvidenceKind::Decision => "decision",
        EvidenceKind::Incident => "incident",
        EvidenceKind::Document => "document",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use facty_model::ost::{PassSignal, Threshold};

    fn root(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-serve-strategy-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn tree() -> OstTree {
        OstTree {
            goal: Goal {
                id: "GOAL-1".into(),
                statement: "every merge names its experiment".into(),
                measure: Some("share of merges".into()),
                horizon: None,
                status: GoalStatus::Active,
                evidence: Vec::new(),
            },
            opportunities: vec![
                Opportunity {
                    id: "OPP-1".into(),
                    parent: None,
                    statement: "reviews are judged alone".into(),
                    status: OpportunityStatus::Validated,
                    evidence: vec![Evidence {
                        kind: EvidenceKind::Document,
                        reference: "docs/discovery/ost.md".into(),
                        note: None,
                        confidence: 1.0,
                    }],
                },
                Opportunity {
                    id: "OPP-2".into(),
                    parent: Some("OPP-1".into()),
                    statement: "nobody can find the verdict later".into(),
                    status: OpportunityStatus::Validated,
                    evidence: Vec::new(),
                },
            ],
            solutions: vec![Solution {
                id: "SOL-1".into(),
                opportunity: "OPP-1".into(),
                statement: "keep the decision".into(),
                bet: Some("it will be read".into()),
                status: SolutionStatus::Testing,
                evidence: Vec::new(),
            }],
            experiments: vec![Experiment {
                id: "EXP-1".into(),
                solution: "SOL-1".into(),
                statement: "a veto is visible after the fact".into(),
                journey: Some("open a review and read why".into()),
                pass_signal: PassSignal {
                    measure: "false rejections".into(),
                    threshold: Threshold::AtMost(0.0),
                    source: "calibration report".into(),
                },
                spec: None,
                status: ExperimentStatus::Missed,
                outcome: None,
                evidence: Vec::new(),
            }],
        }
    }

    #[test]
    fn an_opportunity_with_no_evidence_is_shown_as_unproven_whatever_it_claims() {
        let dir = root("unproven");
        StrategyStore::open(&dir).save(&tree()).unwrap();

        let page = page(&dir);
        assert!(page.present);
        let nested = page.opportunities[0]
            .children
            .iter()
            .find(|o| o.id == "OPP-2")
            .expect("the sub-opportunity is nested under its parent");
        assert_eq!(nested.status, "unproven");
        assert_eq!(nested.tone, "warn");
        assert!(nested.unproven);

        let supported = &page.opportunities[0];
        assert_eq!(supported.status, "validated");
        assert_eq!(page.counts.unproven, 1);
    }

    #[test]
    fn a_sub_opportunity_nests_inside_its_parent_rather_than_sitting_beside_it() {
        let dir = root("depth");
        StrategyStore::open(&dir).save(&tree()).unwrap();
        let page = page(&dir);

        let roots: Vec<&str> = page.opportunities.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(roots, vec!["OPP-1"], "only the root sits at the top");
        assert_eq!(page.opportunities[0].children.len(), 1);
        assert_eq!(page.opportunities[0].children[0].id, "OPP-2");
    }

    #[test]
    fn a_missed_experiment_stays_on_the_tree_and_is_counted() {
        let dir = root("missed");
        StrategyStore::open(&dir).save(&tree()).unwrap();
        let page = page(&dir);

        let experiment = &page.opportunities[0].solutions[0].experiments[0];
        assert_eq!(experiment.status, "missed");
        assert_eq!(experiment.tone, "bad");
        assert_eq!(page.counts.missed, 1);
        assert!(
            experiment.signal.starts_with("at most 0"),
            "the signal is stated as a readable threshold: {}",
            experiment.signal
        );
    }

    #[test]
    fn a_measured_experiment_shows_the_value_it_was_measured_at() {
        let dir = root("measured");
        let mut tree = tree();
        tree.evaluate("EXP-1", Some("0"), "2026-12-11T10:00:00Z", "json:r.json#/misses")
            .expect("evaluate");
        StrategyStore::open(&dir).save(&tree).unwrap();

        let page = page(&dir);
        let experiment = &page.opportunities[0].solutions[0].experiments[0];
        assert_eq!(experiment.status, "met");
        assert_eq!(
            experiment.measured.as_deref(),
            Some("0"),
            "the page shows what the signal read, not only whether it passed"
        );
    }

    #[test]
    fn the_latest_run_shows_against_the_slice_it_built() {
        let dir = root("run");
        StrategyStore::open(&dir).save(&tree()).unwrap();
        facty_store::run::RunStore::open(&dir)
            .save(&facty_store::run::RunRecord {
                experiment: "EXP-1".into(),
                branch: "facty/EXP-1".into(),
                worktree: "/tmp/wt".into(),
                attempts: 2,
                green: true,
                stalled: false,
                committed: Some("abc1234".into()),
                last_output: Vec::new(),
                at: "2026-12-11T10:00:00Z".into(),
            })
            .unwrap();

        let page = page(&dir);
        let run = page.opportunities[0].solutions[0].experiments[0]
            .last_run
            .as_ref()
            .expect("a run is shown");
        assert_eq!(run.outcome, "the tests pass");
        assert_eq!(run.tone, "ok");
        assert_eq!(run.attempts, 2);
        assert_eq!(run.committed.as_deref(), Some("abc1234"));
    }

    #[test]
    fn a_slice_nobody_has_tried_to_build_shows_no_run() {
        let dir = root("no-run");
        StrategyStore::open(&dir).save(&tree()).unwrap();

        let page = page(&dir);
        assert!(page.opportunities[0].solutions[0].experiments[0].last_run.is_none());
    }

    #[test]
    fn a_pull_request_with_a_review_links_to_it_and_one_without_does_not() {
        let dir = root("evidence");
        let mut tree = tree();
        tree.opportunities[0].evidence = vec![
            Evidence {
                kind: EvidenceKind::PullRequest,
                reference: "facty-dev/facty#42".into(),
                note: None,
                confidence: 1.0,
            },
            Evidence {
                kind: EvidenceKind::PullRequest,
                reference: "facty-dev/facty#43".into(),
                note: None,
                confidence: 1.0,
            },
        ];
        StrategyStore::open(&dir).save(&tree).unwrap();
        let decision = facty_gate::Decision {
            verdict: "ready".into(),
            reasons: Vec::new(),
            summary: "Ready.".into(),
            checks: Vec::new(),
            trace: Vec::new(),
            calls: 0,
            tokens: 0,
        };
        ReviewStore::open(&dir)
            .save(
                &facty_store::review::ReviewRecord {
                    repo: "facty-dev/facty".into(),
                    number: 42,
                    head: None,
                    experiment: Some("EXP-1".into()),
                    at: "2026-12-11T09:14:07Z".into(),
                    decision,
                },
                None,
            )
            .unwrap();

        let page = page(&dir);
        let evidence = &page.opportunities[0].evidence;
        assert_eq!(evidence[0].href.as_deref(), Some("/reviews/facty-dev-facty/42"));
        assert_eq!(
            evidence[1].href, None,
            "a pull request the gate has not reviewed is not linked as if it had been"
        );
    }

    #[test]
    fn a_solution_whose_opportunity_is_missing_is_shown_rather_than_lost() {
        let dir = root("orphan");
        let mut tree = tree();
        tree.solutions[0].opportunity = "OPP-404".into();
        StrategyStore::open(&dir).save(&tree).unwrap();

        let page = page(&dir);
        let heading = page
            .opportunities
            .iter()
            .find(|o| o.id.is_empty())
            .expect("orphaned solutions keep a heading");
        assert_eq!(heading.solutions.len(), 1);
        assert!(page.problems.iter().any(|p| p.node == "SOL-1"));
    }

    #[test]
    fn a_repository_without_a_tree_says_so_and_still_renders() {
        let dir = root("absent");
        let page = page(&dir);

        assert!(!page.present);
        assert!(
            page.problem
                .as_deref()
                .is_some_and(|p| p.contains("strategy/tree.json")),
            "the page names the file that is missing: {:?}",
            page.problem
        );
    }

    #[test]
    fn a_tree_that_will_not_parse_is_reported_not_swallowed() {
        let dir = root("broken");
        std::fs::create_dir_all(dir.join("strategy")).unwrap();
        std::fs::write(dir.join("strategy/tree.json"), "{").unwrap();

        let page = page(&dir);
        assert!(!page.present);
        assert!(page.problem.is_some());
    }
}
