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
    Solution, SolutionStatus, Stage,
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
    /// The rung the product has reached: the lowest one any slice has reached,
    /// in words. Absent when the tree states no slices.
    pub stage: Option<String>,
    /// How many slices sit on each rung, spike first, empty rungs left out.
    pub stages: Vec<StageCount>,
    /// Every problem, as a flat list, so a form can offer them by name rather
    /// than asking a person to type an id.
    /// True when the outcome can be stated from this page: there is no tree
    /// yet, or the one there states no outcome. A tree that fails to parse is
    /// deliberately excluded — a form over a file nobody can read would invite
    /// overwriting whatever it holds.
    pub can_state_the_outcome: bool,
    pub choices: Vec<Choice>,
    /// True when the page is the read-only view a person sends on: the same
    /// tree, with every form and every draft hidden. It shares the template so
    /// the two cannot disagree about what the tree says.
    pub brief: bool,
    pub root: String,
}

#[derive(Serialize, Clone)]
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

#[derive(Serialize, Clone)]
pub struct GoalView {
    pub id: String,
    pub statement: String,
    pub status: String,
    pub tone: &'static str,
    pub measure: Option<String>,
    pub horizon: Option<String>,
    pub evidence: Vec<EvidenceView>,
}

#[derive(Serialize, Clone)]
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

#[derive(Serialize, Clone)]
pub struct SolutionView {
    pub id: String,
    pub statement: String,
    pub bet: Option<String>,
    pub status: String,
    pub tone: &'static str,
    pub evidence: Vec<EvidenceView>,
    pub experiments: Vec<ExperimentView>,
    /// How many of this bet's slices sit on each rung, spike first, including
    /// the empty ones: a rail with gaps is how a person sees what was tried.
    pub stages: Vec<StageCount>,
    /// The rung the bet sits on — the lowest one any of its slices reached, the
    /// same rule the product's own rung follows. Absent when it has no slices.
    pub reached: Option<String>,
    /// The last answer the model gave at this bet, when somebody asked. A draft,
    /// not a node: accepting one is a separate act, and until then it is not in
    /// the tree.
    pub proposal: Option<ProposalView>,
}

/// A draft on the page: what the model said, and what the tree made of it.
///
/// The time and the model are on the surface because a person deciding whether
/// to trust a proposal is entitled to know what wrote it.
#[derive(Serialize, Clone)]
pub struct ProposalView {
    pub at: String,
    pub model: String,
    pub accepted: Vec<facty_gate::slices::Accepted>,
    pub refused: Vec<facty_gate::slices::Refused>,
}

impl From<crate::proposals::Draft> for ProposalView {
    fn from(draft: crate::proposals::Draft) -> ProposalView {
        ProposalView {
            at: draft.at,
            model: draft.model,
            accepted: draft.judged.accepted,
            refused: draft.judged.refused,
        }
    }
}

#[derive(Serialize, Clone)]
pub struct ExperimentView {
    pub id: String,
    pub statement: String,
    pub journey: Option<String>,
    pub status: String,
    pub tone: &'static str,
    /// How far the slice has gone, in the words a person reads: "Spike",
    /// "Proof of principle", "Proof of concept", "Minimum viable product".
    pub stage: String,
    /// The same rung as the file spells it, so a form can submit it.
    pub stage_word: String,
    /// Which half of the loop it is in, in words: "Diverging" or "Converging".
    pub mode: String,
    /// Where it is in the feature lifecycle, in the words §12.4 uses: "in hand",
    /// "in review", "landed", "measured". Derived from the artifacts, so it cannot be
    /// edited into being — producing the artifact is the only way to move a slice.
    pub phase: String,
    /// Whether this slice is somebody's work right now, which is the question the
    /// page exists to answer.
    pub in_hand: bool,
    /// The half it would move to, in words, so the button says what it does.
    pub mode_next: String,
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
#[derive(Serialize, Clone)]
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
#[derive(Serialize, Clone)]
pub struct ServedBy {
    pub repo: String,
    pub number: u64,
    pub verdict: String,
    pub tone: &'static str,
    /// The verdict card in this dashboard.
    pub href: String,
    /// The pull request on the forge, when the host is one we can link to.
    pub url: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct EvidenceView {
    /// The kind, in words.
    pub kind: String,
    pub reference: String,
    pub note: Option<String>,
    /// Where the evidence can be followed, when it can.
    pub href: Option<String>,
}

/// One rung of the ladder, with how many slices are on it.
#[derive(Serialize, Clone)]
pub struct StageCount {
    pub wording: String,
    pub count: usize,
}

/// One rung, as a form offers it.
#[derive(Serialize, Clone)]
pub struct StageOption {
    pub word: String,
    pub wording: String,
    pub selected: bool,
}

/// The ladder, for a form, with the slice's own rung marked.
pub fn stage_options(current: Stage) -> Vec<StageOption> {
    [Stage::Spike, Stage::ProofOfPrinciple, Stage::ProofOfConcept, Stage::Mvp]
        .into_iter()
        .map(|rung| StageOption {
            word: rung.as_str().to_string(),
            wording: rung.wording().to_string(),
            selected: rung == current,
        })
        .collect()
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
    let (tree, problem, absent) = match loaded {
        Ok(Some(tree)) => (tree, None, false),
        Ok(None) => (
            OstTree::default(),
            Some(format!(
                "This repository has no strategy tree yet. Write {} to state the outcome it serves.",
                facty_store::strategy::STRATEGY
            )),
            true,
        ),
        Err(error) => (OstTree::default(), Some(error.to_string()), false),
    };
    let mut page = view(&tree, &ReviewStore::open(root), root);
    page.present = problem.is_none();
    page.problem = problem;
    // A tree that will not parse is excluded on purpose: a form over a file
    // nobody can read would invite overwriting whatever it holds.
    page.can_state_the_outcome = absent || (page.present && tree.goal.statement.trim().is_empty());
    page
}

/// The tree as the store holds it, for a caller that needs the artifact rather
/// than the view: the interview's chain reads the tree itself. A missing tree
/// is the empty one — "nobody has written one" is a state, not a failure.
pub fn tree_of(root: &Path) -> Result<OstTree, String> {
    match StrategyStore::open(root).load() {
        Ok(Some(tree)) => Ok(tree),
        Ok(None) => Ok(OstTree::default()),
        Err(error) => Err(error.to_string()),
    }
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
    let mut opportunities = subtree(tree, None, reviews, &records, &runs, root);

    // A solution whose opportunity does not exist would be invisible: the walk
    // is over opportunities. Show it under its own heading rather than losing
    // it, and let `problems` say what is wrong.
    let known: Vec<&str> = tree.opportunities.iter().map(|o| o.id.as_str()).collect();
    let orphans: Vec<SolutionView> = tree
        .solutions
        .iter()
        .filter(|s| !known.contains(&s.opportunity.as_str()))
        .map(|s| solution_view(s, tree, reviews, &records, &runs, root))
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
        goal: (!tree.goal.statement.trim().is_empty()).then(|| goal_view(&tree.goal, reviews)),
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
        stage: tree.stage().map(|rung| rung.wording().to_string()),
        stages: tree
            .stages()
            .into_iter()
            .map(|(rung, count)| StageCount {
                wording: rung.wording().to_string(),
                count,
            })
            .collect(),
        can_state_the_outcome: false,
        brief: false,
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
    root: &Path,
) -> Vec<OpportunityView> {
    tree.opportunities
        .iter()
        .filter(|o| o.parent.as_deref() == parent)
        .map(|opportunity| {
            let mut view = opportunity_view(opportunity, reviews);
            view.children = subtree(tree, Some(&opportunity.id), reviews, records, runs, root);
            view.solutions = tree
                .solutions_for(&opportunity.id)
                .map(|solution| solution_view(solution, tree, reviews, records, runs, root))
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
    root: &Path,
) -> SolutionView {
    let experiments: Vec<&Experiment> = tree.experiments_for(&solution.id).collect();
    let (stages, reached) = ladder(&experiments);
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
        experiments: experiments
            .iter()
            .map(|experiment| experiment_view(root, tree, experiment, reviews, records, runs))
            .collect(),
        stages,
        reached,
        proposal: crate::proposals::read(root, &solution.id).map(ProposalView::from),
    }
}

/// The four rungs, with how many slices sit on each, and the lowest one reached.
///
/// Empty rungs are kept because the gaps are the information: a bet with three
/// spikes and nothing above them reads differently from a bet with one slice at
/// a proof of concept.
fn ladder(experiments: &[&Experiment]) -> (Vec<StageCount>, Option<String>) {
    let rungs = [Stage::Spike, Stage::ProofOfPrinciple, Stage::ProofOfConcept, Stage::Mvp];
    let stages = rungs
        .iter()
        .map(|rung| StageCount {
            wording: rung.wording().to_string(),
            count: experiments
                .iter()
                .filter(|experiment| experiment.stage == *rung)
                .count(),
        })
        .collect();
    let reached = rungs
        .iter()
        .find(|rung| experiments.iter().any(|experiment| experiment.stage == **rung))
        .map(|rung| rung.wording().to_string());
    (stages, reached)
}

fn experiment_view(
    root: &Path,
    tree: &OstTree,
    experiment: &Experiment,
    reviews: &ReviewStore,
    records: &[ReviewRecord],
    runs: &[facty_store::run::RunRecord],
) -> ExperimentView {
    ExperimentView {
        id: experiment.id.clone(),
        statement: experiment.statement.clone(),
        journey: experiment.journey.clone(),
        status: experiment.status.as_str().to_string(),
        stage: experiment.stage.wording().to_string(),
        stage_word: experiment.stage.as_str().to_string(),
        mode: experiment.mode.wording().to_string(),
        mode_next: experiment.mode.other().wording().to_string(),
        phase: facty_store::phase::of(root, tree, experiment).name().to_string(),
        in_hand: facty_store::phase::of(root, tree, experiment).in_hand(),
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
        evidence: evidence_views(&experiment.evidence, reviews),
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
            url: facty_forge::web::pull_url(&record.repo, record.number),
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
                stage: Stage::ProofOfConcept,
                mode: facty_model::ost::Mode::Converge,
                spec: None,
                status: ExperimentStatus::Missed,
                outcome: None,
                landed_at: None,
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
            summary: "Ready.".into(),
            ..Default::default()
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
    /// The form that states the outcome appears in exactly the two states where
    /// stating it is possible: no tree yet, or a tree with no outcome.
    #[test]
    fn the_outcome_can_be_stated_only_when_there_is_none() {
        let empty = root("no-tree-yet");
        assert!(page(&empty).can_state_the_outcome);

        let stated = root("stated");
        StrategyStore::open(&stated).save(&tree()).unwrap();
        assert!(!page(&stated).can_state_the_outcome);

        let broken = root("broken");
        std::fs::create_dir_all(broken.join("strategy")).unwrap();
        std::fs::write(broken.join("strategy/tree.json"), "{ not json").unwrap();
        assert!(
            !page(&broken).can_state_the_outcome,
            "a tree nobody can read must not be overwritten by a form"
        );
    }

    /// A bet carries its own rung ladder, and the gaps are kept.
    #[test]
    fn a_bet_shows_how_many_slices_sit_on_each_rung() {
        let dir = root("ladder");
        let mut tree = tree();
        tree.experiments.push(facty_model::ost::Experiment {
            id: "EXP-2".into(),
            solution: "SOL-1".into(),
            statement: "the flat view scans".into(),
            journey: None,
            pass_signal: PassSignal {
                measure: "clicks to a verdict".into(),
                threshold: Threshold::AtMost(3.0),
                source: "json:report.json#/clicks".into(),
            },
            stage: Stage::Spike,
            mode: facty_model::ost::Mode::Diverge,
            spec: None,
            status: ExperimentStatus::Running,
            outcome: None,
            landed_at: None,
            evidence: Vec::new(),
        });
        StrategyStore::open(&dir).save(&tree).unwrap();

        let page = page(&dir);
        let solution = &page.opportunities[0].solutions[0];
        let counts: Vec<usize> = solution.stages.iter().map(|stage| stage.count).collect();

        assert_eq!(counts, vec![1, 0, 1, 0], "spike and proof of concept, gaps kept");
        assert_eq!(
            solution.reached.as_deref(),
            Some("Spike"),
            "the bet sits on the lowest rung any of its slices reached"
        );
    }

    /// A slice's evidence is projected. It used to be thrown away, so a slice
    /// with four citations showed none of them.
    #[test]
    fn a_slice_shows_the_evidence_attached_to_it() {
        let dir = root("slice-evidence");
        let mut tree = tree();
        tree.experiments[0].evidence = vec![Evidence {
            kind: EvidenceKind::Document,
            reference: "docs/discovery/ost.md".into(),
            note: None,
            confidence: 1.0,
        }];
        StrategyStore::open(&dir).save(&tree).unwrap();

        let page = page(&dir);
        let evidence = &page.opportunities[0].solutions[0].experiments[0].evidence;

        assert_eq!(evidence.len(), 1);
        assert_eq!(evidence[0].reference, "docs/discovery/ost.md");
    }
}

// ---------------------------------------------------------------------------
// One slice, in full.
//
// The Strategy page answers "what is the shape of our strategy". This answers
// "where is this slice", which is the question a person actually acts on. It is
// the same data one level down, plus the two things that only make sense for a
// single slice: the spec's own words, and the step that advances it.
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct SlicePage {
    pub present: bool,
    pub problem: Option<String>,
    pub id: String,
    /// The slice as the tree shows it.
    pub experiment: Option<ExperimentView>,
    /// The problem it serves, as the person who has it described it.
    pub serves: Option<String>,
    pub serves_id: String,
    pub solution: Option<String>,
    pub solution_id: String,
    /// The spec, when one has been derived: where it lives and what it says.
    pub spec_path: Option<String>,
    pub spec: Option<String>,
    /// Every attempt, newest first.
    pub runs: Vec<RunView>,
    /// The pull requests that named this slice.
    pub reviews: Vec<ServedBy>,
    pub signal: SignalView,
    /// True while a run has a worktree open: the loop refuses a second one, so
    /// the worktree is the lock.
    pub running: bool,
    /// Where the run's own output goes, when a run is going.
    pub log: Option<String>,
    /// The `owner/repo` the checkout would open a pull request against, read
    /// from its origin. Absent means the run cannot ship, and the form says so
    /// rather than failing after the work is done.
    pub remote: Option<String>,
    /// The ladder, with this slice's rung marked, so a person can move it.
    pub stages: Vec<StageOption>,
    /// What to do next, in order. Empty means the slice is where it should be.
    pub next: Vec<NextStep>,
    pub root: String,
}

#[derive(Serialize)]
pub struct SignalView {
    pub measure: String,
    pub threshold: String,
    pub source: String,
    /// What the artifact says right now, or why nothing could be read.
    pub reading: String,
    /// `Some(true)` when the reading passes the threshold, `Some(false)` when
    /// it does not, `None` when there was nothing to compare.
    pub passing: Option<bool>,
}

#[derive(Serialize, Debug)]
pub struct NextStep {
    /// What this step gets you, in words.
    pub what: String,
    /// The command, exactly as it would be typed.
    pub command: String,
}

/// The slice, or a page saying why there is none.
pub fn slice(root: &Path, id: &str) -> SlicePage {
    let mut page = SlicePage {
        present: false,
        problem: None,
        id: id.to_string(),
        experiment: None,
        serves: None,
        serves_id: String::new(),
        solution: None,
        solution_id: String::new(),
        spec_path: None,
        spec: None,
        remote: crate::strategy_actions::repo_slug(root),
        runs: Vec::new(),
        reviews: Vec::new(),
        signal: SignalView {
            measure: String::new(),
            threshold: String::new(),
            source: String::new(),
            reading: String::new(),
            passing: None,
        },
        running: false,
        log: None,
        stages: Vec::new(),
        next: Vec::new(),
        root: root.display().to_string(),
    };

    let tree = match StrategyStore::open(root).load() {
        Ok(Some(tree)) => tree,
        Ok(None) => {
            page.problem = Some("this repository has no strategy tree yet".into());
            return page;
        }
        Err(error) => {
            page.problem = Some(error.to_string());
            return page;
        }
    };
    let Some(experiment) = tree.experiments.iter().find(|e| e.id == id) else {
        page.problem = Some(format!("{id} is not a slice in this tree"));
        return page;
    };
    page.stages = stage_options(experiment.stage);

    let reviews = ReviewStore::open(root);
    let records = reviews.list().unwrap_or_default();
    let runs = facty_store::run::RunStore::open(root).list().unwrap_or_default();

    page.present = true;
    page.experiment = Some(experiment_view(root, &tree, experiment, &reviews, &records, &runs));
    page.runs = runs.iter().filter(|run| run.experiment == id).map(run_view).collect();
    page.reviews = served_by(experiment, &records);

    if let Some(solution) = tree.solutions.iter().find(|s| s.id == experiment.solution) {
        page.solution = Some(solution.statement.clone());
        page.solution_id = solution.id.clone();
        if let Some(problem) = tree.opportunities.iter().find(|o| o.id == solution.opportunity) {
            page.serves = Some(problem.statement.clone());
            page.serves_id = problem.id.clone();
        }
    }

    if let Some(path) = &experiment.spec {
        page.spec_path = Some(path.clone());
        page.spec = std::fs::read_to_string(root.join(path)).ok();
    }

    let reading = facty_store::signal::read(root, id, &experiment.pass_signal.source);
    page.signal = SignalView {
        measure: experiment.pass_signal.measure.clone(),
        threshold: experiment.pass_signal.threshold.wording(),
        source: experiment.pass_signal.source.clone(),
        reading: reading.detail,
        passing: reading
            .measured
            .as_deref()
            .map(|value| experiment.pass_signal.threshold.passes(value)),
    };

    // A worktree outlives the run that made it, so its existence alone would
    // claim a run is going forever. A record is the outcome: once one exists,
    // the run has finished whatever it left on disk.
    if root.join(".facty/worktrees").join(format!("run-{id}")).exists() {
        page.log = Some(format!("{}/{id}.log", facty_store::run::RUNS));
        page.running = page.runs.is_empty();
    }
    page.next = next_steps(&page, experiment);
    page
}

/// The slice page when there is no repository to read at all.
pub fn unavailable_slice(id: &str, problem: String) -> SlicePage {
    let mut page = slice(Path::new(""), id);
    page.problem = Some(problem);
    page
}

/// A timestamp as a person reads it. The record keeps the exact value; the
/// screen does not need six digits of sub-second precision to say when.
pub fn when(at: &str) -> String {
    at.parse::<jiff::Timestamp>()
        .map(|stamp| stamp.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|_| at.to_string())
}

fn run_view(run: &facty_store::run::RunRecord) -> RunView {
    RunView {
        outcome: run.outcome(),
        tone: match (run.green, run.stalled) {
            (true, _) => "ok",
            (false, true) => "warn",
            (false, false) => "bad",
        },
        attempts: run.attempts,
        branch: run.branch.clone(),
        committed: run.short_commit().map(str::to_string),
        at: when(&run.at),
        tail: run.last_output.iter().rev().take(6).rev().cloned().collect(),
    }
}

/// The step that comes next, derived from what exists rather than from a plan.
///
/// One step at a time, and each one names the command that takes it: a slice
/// that lists four things to do is a slice somebody will not start.
fn next_steps(page: &SlicePage, experiment: &Experiment) -> Vec<NextStep> {
    let id = &experiment.id;
    let command = |what: &str, command: String| NextStep {
        what: what.to_string(),
        command,
    };

    if page.spec.is_none() {
        return vec![command(
            "Write down what this slice entails, from its journey and this repository's ontology",
            format!("./facty strategy spec {id}"),
        )];
    }

    if page.runs.is_empty() {
        return vec![command(
            "Work it: a harness edits until the repository's own tests pass",
            format!("./facty run {id} --proposer ./scripts/vibe-harness.sh"),
        )];
    }

    let last = &page.runs[0];
    if last.committed.is_none() {
        return vec![command(
            "Nothing was committed: read what the tests said above, then run it again",
            format!("./facty run {id} --proposer ./scripts/vibe-harness.sh"),
        )];
    }

    if page.reviews.is_empty() {
        return vec![command(
            "Push the branch and open the pull request",
            format!(
                "./facty run {id} --push --open-pr owner/repo   (or push {} yourself)",
                last.branch
            ),
        )];
    }

    if let Some(blocked) = page.reviews.iter().find(|pull| pull.verdict == "blocked") {
        return vec![command(
            "The gate blocked the pull request: read what it named, fix it, and push again",
            format!("open {} in the review screen", blocked.href),
        )];
    }

    if let Some(unproven) = page.reviews.iter().find(|pull| pull.verdict == "unproven") {
        return vec![command(
            "The gate could not sense this change, so it is neither proven nor refused: \
             pin its claims and judge it again",
            format!("open {} in the review screen", unproven.href),
        )];
    }

    if page.signal.passing.is_none() {
        return vec![command(
            "Read the pass signal: it decides whether the slice moved anything",
            format!("./facty strategy experiment-evaluate {id}"),
        )];
    }

    Vec::new()
}

#[cfg(test)]
mod slice_tests {
    use super::*;
    use facty_model::ost::{PassSignal, Threshold};

    fn root(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("facty-slice-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn seed(root: &Path) {
        StrategyStore::open(root)
            .edit(|tree| {
                tree.set_goal("the maintainer trusts the merge", None, None)?;
                tree.add_opportunity("claims without evidence", None, OpportunityStatus::Supported)?;
                tree.add_solution("OPP-1", "keep the decision", Some("it will be read".into()))?;
                tree.add_experiment(
                    "SOL-1",
                    "a veto can be found after the fact",
                    Some("open a review and read why".to_string()),
                    PassSignal {
                        measure: "false rejections".into(),
                        threshold: Threshold::AtMost(0.0),
                        source: "json:report.json#/misses".into(),
                    },
                )?;
                Ok(())
            })
            .expect("seed");
    }

    fn run(root: &Path, green: bool) {
        facty_store::run::RunStore::open(root)
            .save(&facty_store::run::RunRecord {
                experiment: "EXP-1".into(),
                branch: "facty/EXP-1".into(),
                worktree: "/tmp/wt".into(),
                attempts: 2,
                green,
                stalled: !green,
                committed: green.then(|| "abc1234".into()),
                last_output: Vec::new(),
                at: "2026-12-11T10:00:00Z".into(),
            })
            .expect("run record");
    }

    #[test]
    fn a_slice_with_no_spec_is_told_to_write_one_first() {
        let dir = root("no-spec");
        seed(&dir);

        let page = slice(&dir, "EXP-1");

        assert!(page.present);
        assert_eq!(page.next.len(), 1);
        assert!(page.next[0].command.ends_with("strategy spec EXP-1"), "{:?}", page.next);
        assert_eq!(page.serves.as_deref(), Some("claims without evidence"));
        assert_eq!(page.serves_id, "OPP-1");
        assert_eq!(page.solution.as_deref(), Some("keep the decision"));
    }

    #[test]
    fn a_spec_but_no_run_is_told_to_work_it() {
        let dir = root("no-run");
        seed(&dir);
        std::fs::create_dir_all(dir.join("strategy/specs")).unwrap();
        std::fs::write(dir.join("strategy/specs/EXP-1.md"), "# EXP-1\n").unwrap();
        StrategyStore::open(&dir)
            .edit(|tree| {
                tree.experiments[0].spec = Some("strategy/specs/EXP-1.md".into());
                Ok(())
            })
            .unwrap();

        let page = slice(&dir, "EXP-1");

        assert!(page.spec.as_deref().unwrap().starts_with("# EXP-1"));
        assert!(page.next[0].command.contains("run EXP-1"), "{:?}", page.next);
    }

    #[test]
    fn a_green_run_with_no_pull_request_is_told_to_push() {
        let dir = root("green");
        seed(&dir);
        std::fs::create_dir_all(dir.join("strategy/specs")).unwrap();
        std::fs::write(dir.join("strategy/specs/EXP-1.md"), "# EXP-1\n").unwrap();
        StrategyStore::open(&dir)
            .edit(|tree| {
                tree.experiments[0].spec = Some("strategy/specs/EXP-1.md".into());
                Ok(())
            })
            .unwrap();
        run(&dir, true);

        let page = slice(&dir, "EXP-1");

        assert_eq!(page.runs.len(), 1);
        assert_eq!(page.runs[0].outcome, "the tests pass");
        assert!(
            page.next[0].command.contains("--push --open-pr"),
            "the next step names the command that publishes: {:?}",
            page.next[0].command
        );
        assert!(page.next[0].what.contains("pull request"));
    }

    #[test]
    fn a_stalled_run_is_told_to_read_the_failures_rather_than_to_push() {
        let dir = root("stalled");
        seed(&dir);
        std::fs::create_dir_all(dir.join("strategy/specs")).unwrap();
        std::fs::write(dir.join("strategy/specs/EXP-1.md"), "# EXP-1\n").unwrap();
        StrategyStore::open(&dir)
            .edit(|tree| {
                tree.experiments[0].spec = Some("strategy/specs/EXP-1.md".into());
                Ok(())
            })
            .unwrap();
        run(&dir, false);

        let page = slice(&dir, "EXP-1");

        assert!(page.next[0].what.contains("Nothing was committed"), "{:?}", page.next);
    }

    #[test]
    fn a_blocked_pull_request_is_what_needs_doing_not_the_signal() {
        let dir = root("blocked");
        seed(&dir);
        std::fs::create_dir_all(dir.join("strategy/specs")).unwrap();
        std::fs::write(dir.join("strategy/specs/EXP-1.md"), "# EXP-1\n").unwrap();
        StrategyStore::open(&dir)
            .edit(|tree| {
                tree.experiments[0].spec = Some("strategy/specs/EXP-1.md".into());
                Ok(())
            })
            .unwrap();
        run(&dir, true);
        facty_store::review::ReviewStore::open(&dir)
            .save(
                &facty_store::review::ReviewRecord {
                    repo: "facty-dev/facty".into(),
                    number: 7,
                    head: None,
                    experiment: Some("EXP-1".into()),
                    at: "2026-12-11T10:00:00Z".into(),
                    decision: facty_gate::Decision {
                        verdict: "blocked".into(),
                        reasons: vec!["hollow-test".into()],
                        summary: "Blocked.".into(),
                        checks: Vec::new(),
                        trace: Vec::new(),
                        calls: 0,
                        tokens: 0,
                        explanations: Vec::new(),
                        ..Default::default()
                    },
                },
                None,
            )
            .unwrap();

        let page = slice(&dir, "EXP-1");

        assert_eq!(page.next.len(), 1);
        assert!(
            page.next[0].what.contains("blocked the pull request"),
            "{:?}",
            page.next
        );
        assert!(page.next[0].command.contains("/reviews/"), "{:?}", page.next);
    }

    #[test]
    fn the_signal_is_read_against_the_artifact_and_says_whether_it_passes() {
        let dir = root("signal");
        seed(&dir);
        std::fs::write(dir.join("report.json"), r#"{"misses": 0}"#).unwrap();

        let page = slice(&dir, "EXP-1");

        assert_eq!(page.signal.passing, Some(true));
        assert!(page.signal.reading.contains("is 0"), "{}", page.signal.reading);

        std::fs::write(dir.join("report.json"), r#"{"misses": 3}"#).unwrap();
        assert_eq!(slice(&dir, "EXP-1").signal.passing, Some(false));

        std::fs::remove_file(dir.join("report.json")).unwrap();
        let unreadable = slice(&dir, "EXP-1");
        assert_eq!(unreadable.signal.passing, None);
        assert!(unreadable.signal.reading.contains("could not be read"));
    }

    #[test]
    fn an_unknown_slice_says_so_instead_of_rendering_an_empty_one() {
        let dir = root("unknown");
        seed(&dir);

        let page = slice(&dir, "EXP-404");

        assert!(!page.present);
        assert!(page.problem.unwrap().contains("not a slice"));
    }
}
