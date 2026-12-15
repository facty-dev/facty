//! The projection against the artifacts it projects.
//!
//! Two claims to prove, and neither is provable from a unit test with a fake:
//! that a committed tree becomes rows that say the same thing as the tree, and
//! that a review record becomes frames a query can count. So these tests write
//! real artifacts into a scratch checkout, project them into the real database,
//! and read them back through the models and the SQL the screens use.

use std::path::{Path, PathBuf};

use app::models::{StrategyEvidence, StrategyExperiment, StrategyGoal, StrategyOpportunity};
use app::services::{judgement, strategy};
use facty_gate::{Check, Decision};
use facty_model::ost::{Evidence, EvidenceKind, OstTree, PassSignal, Threshold};
use facty_store::review::{ReviewRecord, ReviewStore};
use facty_store::strategy::StrategyStore;
use laravel::Application;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-projection-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

/// A tree with a goal, a problem under another problem, a bet and a slice whose
/// signal is already read — enough shape that the projection has to handle
/// nesting, references and a nullable outcome at once.
fn seed(root: &Path) {
    let mut tree = OstTree::default();
    tree.set_goal(
        "the maintainer trusts the merge",
        Some("false rejections".to_string()),
        Some("this quarter".to_string()),
    )
    .expect("goal");
    tree.add_opportunity(
        "the verdict is invisible",
        None,
        facty_model::ost::OpportunityStatus::Supported,
    )
    .expect("problem");
    tree.add_opportunity(
        "nobody knows which slice a change serves",
        Some("OPP-1"),
        facty_model::ost::OpportunityStatus::Supported,
    )
    .expect("nested problem");
    tree.add_solution(
        "OPP-2",
        "the slice names itself in the diff",
        Some("naming it makes the outcome checkable".into()),
    )
    .expect("bet");
    tree.add_experiment(
        "SOL-1",
        "a change names its slice",
        Some("a developer opens a pull request and sees the slice it serves".into()),
        PassSignal {
            measure: "pull requests naming a slice".into(),
            threshold: Threshold::AtLeast(1.0),
            source: "reviews:ready".into(),
        },
    )
    .expect("slice");
    tree.attach_evidence(
        "EXP-1",
        Evidence {
            kind: EvidenceKind::PullRequest,
            reference: "facty-dev/facty#42".into(),
            note: Some("the first one".into()),
            confidence: 1.0,
        },
    )
    .expect("evidence");
    tree.evaluate("EXP-1", Some("3"), "2026-12-11T09:00:00Z", "reviews:ready")
        .expect("evaluate");

    StrategyStore::open(root).save(&tree).expect("committed");
}

fn review(root: &Path, number: u64, checks: Vec<Check>, verdict: &str) -> ReviewRecord {
    let record = ReviewRecord {
        repo: "facty-dev/facty".into(),
        number,
        head: Some("abc1234".into()),
        experiment: Some("EXP-1".into()),
        at: "2026-12-11T09:05:00Z".into(),
        decision: Decision {
            verdict: verdict.into(),
            reasons: checks
                .iter()
                .filter(|check| check.fired)
                .map(|check| check.rule.clone())
                .collect(),
            summary: "Blocked: the pull request's tests assert nothing.".into(),
            checks,
            trace: vec!["R1 fires".into()],
            calls: 0,
            tokens: 0,
            explanations: Vec::new(),
            ..Default::default()
        },
    };
    ReviewStore::open(root)
        .save(&record, None)
        .expect("the record is written");
    record
}

/// A tree that commits becomes rows that agree with it, field by field, and the
/// nested problems carry their ancestry.
#[laravel::test]
async fn a_committed_tree_becomes_the_same_tree_in_rows(_app: Application) {
    let root = scratch("tree");
    seed(&root);

    let synced = strategy::sync(&root).await.expect("the tree projects");
    assert_eq!(synced.opportunities, 2);
    assert_eq!(synced.solutions, 1);
    assert_eq!(synced.experiments, 1);
    assert_eq!(synced.evidence, 1);

    let goal = StrategyGoal::query()
        .first()
        .await
        .expect("the goal is readable")
        .expect("the goal is projected");
    assert_eq!(goal.statement, "the maintainer trusts the merge");
    assert_eq!(goal.measure.as_deref(), Some("false rejections"));

    let slice = StrategyExperiment::query()
        .find("EXP-1")
        .await
        .expect("the slice is readable")
        .expect("the slice is projected");
    assert_eq!(slice.statement, "a change names its slice");
    assert_eq!(slice.signal_source, "reviews:ready");
    assert_eq!(slice.stage, "spike", "a slice is born a spike");
    assert_eq!(slice.threshold_kind, "at-least");
    assert_eq!(slice.threshold_number, Some(1.0));
    assert_eq!(slice.outcome_measured.as_deref(), Some("3"));
    assert_eq!(slice.outcome_status.as_deref(), Some("met"));
    assert_eq!(
        slice.path, "goal_1.opp_1.opp_2.sol_1.exp_1",
        "a slice's path is the whole vertical slice: goal, problem, bet, slice"
    );

    let nested = StrategyOpportunity::query()
        .find("OPP-2")
        .await
        .expect("the nested problem is readable")
        .expect("the nested problem is projected");
    assert_eq!(nested.parent_id.as_deref(), Some("OPP-1"));
    assert_eq!(nested.path, "goal_1.opp_1.opp_2", "the ancestry is the whole chain");
}

/// Syncing twice is syncing once: the projection is replaced, not appended to.
#[laravel::test]
async fn a_second_sync_replaces_the_first(_app: Application) {
    let root = scratch("idempotent");
    seed(&root);

    strategy::sync(&root).await.expect("first sync");
    strategy::sync(&root).await.expect("second sync");

    let evidence = StrategyEvidence::query().get().await.expect("evidence is readable");
    assert_eq!(evidence.len(), 1, "evidence is not duplicated: {evidence:?}");
    let problems = StrategyOpportunity::query().get().await.expect("problems are readable");
    assert_eq!(problems.len(), 2);
}

/// The reverse lookup a review card needs: which slice does this pull request
/// back? It answers by the index on the reference, not by scanning the tree.
#[laravel::test]
async fn a_pull_request_finds_the_slice_it_is_evidence_for(_app: Application) {
    let root = scratch("lookup");
    seed(&root);
    strategy::sync(&root).await.expect("the tree projects");

    let found = strategy::slice_for_reference("facty-dev/facty#42")
        .await
        .expect("the lookup runs");
    assert_eq!(found.as_deref(), Some("EXP-1"));

    let absent = strategy::slice_for_reference("facty-dev/facty#99")
        .await
        .expect("the lookup runs");
    assert_eq!(absent, None, "a reference nobody attached is not a guess");
}

/// The ltree query: one problem, everything under it — nested problems, the
/// bets that answer them and the slices those bets are tested by — in one round
/// trip, in tree order.
#[laravel::test]
async fn a_problem_answers_with_everything_under_it(_app: Application) {
    let root = scratch("subtree");
    seed(&root);
    strategy::sync(&root).await.expect("the tree projects");

    let subtree = strategy::subtree("OPP-1").await.expect("the subtree runs");
    let ids: Vec<&str> = subtree.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(
        ids,
        ["OPP-1", "OPP-2", "SOL-1", "EXP-1"],
        "the branch comes back as the vertical slice it is"
    );
    let kinds: Vec<&str> = subtree.iter().map(|row| row.kind.as_str()).collect();
    assert_eq!(kinds, ["opportunity", "opportunity", "solution", "experiment"]);

    let bet = strategy::subtree("SOL-1").await.expect("the subtree runs");
    let ids: Vec<&str> = bet.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, ["SOL-1", "EXP-1"], "a bet answers with its slices");

    let slice = strategy::subtree("EXP-1").await.expect("the subtree runs");
    assert_eq!(slice.len(), 1, "a slice is the leaf of the tree");

    let unknown = strategy::subtree("OPP-9").await.expect("the subtree runs");
    assert!(unknown.is_empty(), "an unknown node answers with nothing");
}

/// A verdict becomes frames, and the counts the reviews page shows come back
/// from the database rather than from a scan of the records.
#[laravel::test]
async fn a_verdict_becomes_frames_a_query_can_count(_app: Application) {
    let root = scratch("judgement");
    review(
        &root,
        42,
        vec![
            Check {
                rule: "hollow-test".into(),
                fired: true,
                detail: "5 test lines, no assertion".into(),
                evaluated: true,
            },
            Check {
                rule: "unexplained-file".into(),
                fired: false,
                detail: "every code file falls in a known tree".into(),
                evaluated: true,
            },
        ],
        "blocked",
    );
    review(&root, 43, Vec::new(), "unproven");

    let projected = judgement::sync(&root).await.expect("the records project");
    assert_eq!(projected, 2);

    let claims = judgement::claims().await.expect("the counts are readable");
    let hollow = claims
        .iter()
        .find(|row| row.claim == "hollow-test")
        .expect("the claim is counted");
    assert_eq!(hollow.survives, 1, "it fired once");
    assert_eq!(hollow.retired, 0);
    assert_eq!(
        hollow.title, "The pull request's tests assert nothing",
        "the screen reads the registry's words, not the slug"
    );
    assert_eq!(hollow.observed, "5 test lines, no assertion");

    let file = claims
        .iter()
        .find(|row| row.claim == "unexplained-file")
        .expect("a claim that did not fire is still counted");
    assert_eq!(file.retired, 1, "the evidence retired it");

    let frames = judgement::frames_of("facty-dev/facty#42")
        .await
        .expect("the frames are readable");
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].state, "survives");
    assert_eq!(frames[1].state, "retired");
    assert_eq!(frames[0].claim.as_deref(), Some("hollow-test"));

    let open = judgement::frames_of("facty-dev/facty#43")
        .await
        .expect("the frames are readable");
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].state, "open", "a verdict with no checks is not empty");
    assert_eq!(open[0].claim, None, "nobody formed the claim");
}

/// The slot vocabulary is a query, which is the reason the slots are an hstore:
/// a new slot name shows up here without a migration.
#[laravel::test]
async fn the_slot_vocabulary_is_queryable(_app: Application) {
    let root = scratch("slots");
    review(
        &root,
        42,
        vec![Check {
            rule: "hollow-test".into(),
            fired: true,
            detail: "5 test lines, no assertion".into(),
            evaluated: true,
        }],
        "blocked",
    );
    judgement::sync(&root).await.expect("the records project");

    let vocabulary = judgement::slot_vocabulary().await.expect("the vocabulary is readable");
    let names: Vec<&str> = vocabulary.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["claim", "observed"]);
    assert_eq!(vocabulary[0].1, 1, "one frame fills each slot");
}

/// A re-review of the same pull request replaces its frames instead of counting
/// one pull request twice.
#[laravel::test]
async fn a_re_review_replaces_the_previous_judgement(_app: Application) {
    let root = scratch("re-review");
    review(
        &root,
        42,
        vec![Check {
            rule: "hollow-test".into(),
            fired: true,
            detail: "first look".into(),
            evaluated: true,
        }],
        "blocked",
    );
    judgement::sync(&root).await.expect("first projection");

    review(
        &root,
        42,
        vec![Check {
            rule: "hollow-test".into(),
            fired: false,
            detail: "the assertions are there now".into(),
            evaluated: true,
        }],
        "ready",
    );
    judgement::sync(&root).await.expect("second projection");

    let claims = judgement::claims().await.expect("the counts are readable");
    let hollow = claims
        .iter()
        .find(|row| row.claim == "hollow-test")
        .expect("the claim is counted once");
    assert_eq!(hollow.reviewed, 1, "one pull request, one frame");
    assert_eq!(hollow.retired, 1);
    assert_eq!(hollow.survives, 0);
    assert_eq!(hollow.observed, "the assertions are there now");
}

/// The document, not just its claims: the ten sections in the order ADR-0035
/// gives them, each with the lines a person reads, and the finding the section
/// was built from.
#[laravel::test]
async fn the_document_projects_section_by_section(_app: Application) {
    use facty_gate::judgment::{Finding, Kind};

    let root = scratch("sections");
    let record = ReviewRecord {
        repo: "facty-dev/facty".into(),
        number: 51,
        head: Some("def5678".into()),
        experiment: None,
        at: "2026-12-15T03:00:00Z".into(),
        decision: Decision {
            verdict: "blocked".into(),
            summary: "Blocked: an invariant fired.".into(),
            findings: vec![
                Finding {
                    fact: "F-1".into(),
                    claim: "hollow-test".into(),
                    statement: "5 test lines, no assertion".into(),
                    kind: Kind::Hard,
                    source: "diff".into(),
                },
                Finding {
                    fact: "F-2".into(),
                    claim: String::new(),
                    statement: "one file changed".into(),
                    kind: Kind::Note,
                    source: "diff".into(),
                },
            ],
            checks: vec![Check {
                rule: "hollow-test".into(),
                fired: true,
                detail: "5 test lines, no assertion".into(),
                evaluated: true,
            }],
            ..Default::default()
        },
    };
    ReviewStore::open(&root).save(&record, None).expect("the record");
    judgement::sync(&root).await.expect("the record projects");

    let sections = judgement::sections_of("facty-dev/facty#51")
        .await
        .expect("the sections are readable");
    assert_eq!(sections.len(), 10, "every section is projected, empty or not");
    assert_eq!(sections[0].section, "summary");
    assert_eq!(sections[0].heading, "Summary");
    assert_eq!(sections[0].lines, 1);
    assert!(!sections[0].emptied);
    assert!(
        sections
            .iter()
            .any(|section| section.section == "findings" && section.lines == 2),
        "both findings are lines of the findings section"
    );
    assert!(
        sections
            .iter()
            .any(|section| section.section == "credibility" && section.emptied),
        "a section with nothing to say is projected as empty, not dropped"
    );
    let keys: Vec<&str> = sections.iter().map(|section| section.section.as_str()).collect();
    let promised: Vec<&str> = facty_gate::judgment::SECTIONS.iter().map(|(key, _, _)| *key).collect();
    assert_eq!(keys, promised, "the projection keeps the document's order");

    let kinds = judgement::findings_by_kind().await.expect("the kinds are readable");
    let hard = kinds.iter().find(|row| row.kind == "hard").expect("the invariant");
    assert_eq!(hard.findings, 1);
    assert_eq!(hard.claims, 1, "it bears on a stated claim");
    let note = kinds.iter().find(|row| row.kind == "note").expect("the note");
    assert_eq!(note.claims, 0, "a note bears on no claim");
    assert_eq!(kinds[0].kind, "hard", "strongest kind first");

    let census = judgement::section_census().await.expect("the census is readable");
    let summary = census.iter().find(|row| row.section == "summary").expect("summary");
    assert_eq!(summary.verdicts, 1);
    assert_eq!(summary.empty, 0);
    assert_eq!(summary.lines, 1);
    assert!(
        census
            .iter()
            .find(|row| row.section == "credibility")
            .is_some_and(|row| row.empty == row.verdicts),
        "a claim nobody could evaluate is counted, not skipped"
    );
}

/// The watermark answers one question and only one: is this page still about the
/// records on disk. A new record makes it behind; a replay of the same record does
/// not.
#[laravel::test]
async fn the_watermark_says_when_the_projection_is_behind(_app: Application) {
    use app::services::projection;

    let root = scratch("watermark");
    review(
        &root,
        60,
        vec![Check {
            rule: "hollow-test".into(),
            fired: false,
            detail: "assertions present".into(),
            evaluated: true,
        }],
        "ready",
    );

    let never = judgement::watermark(&root).await;
    assert_eq!(never.at, None, "nobody has projected anything");
    assert_eq!(never.present, 1);
    assert!(!never.current);
    assert!(never.saying("verdicts").contains("never been projected"));

    judgement::sync(&root).await.expect("the record projects");
    let current = judgement::watermark(&root).await;
    assert!(current.current, "the projection matches the record exactly");
    assert!(current.saying("verdicts").contains("nothing has changed since"));
    assert_eq!(projection::recorded(projection::JUDGEMENT).await.unwrap().unwrap().1, 1);

    review(&root, 61, Vec::new(), "unproven");
    let behind = judgement::watermark(&root).await;
    assert!(!behind.current, "a record the projection has not seen");
    assert_eq!(behind.present, 2);
    assert_eq!(behind.projected, Some(1));
    assert!(behind.behind());
    assert!(behind.saying("verdicts").contains("there are 2 on disk now"));
}

/// A tree edited by hand — even only in its whitespace — is a tree the projection
/// has not seen. That is why the watermark hashes bytes rather than comparing
/// parsed nodes.
#[laravel::test]
async fn an_edited_tree_is_a_tree_the_projection_has_not_seen(_app: Application) {
    let root = scratch("watermark-tree");
    seed(&root);
    strategy::sync(&root).await.expect("the tree projects");
    assert!(strategy::watermark(&root).await.current);

    let path = StrategyStore::open(&root).path();
    let mut text = std::fs::read_to_string(&path).expect("the tree is readable");
    text.push('\n');
    std::fs::write(&path, text).expect("the tree is writable");

    let after = strategy::watermark(&root).await;
    assert!(!after.current, "the bytes changed");
    assert_eq!(after.present, 5, "a goal, two problems, a bet and a slice");
    assert!(after.saying("slices").contains("behind them"));
}
