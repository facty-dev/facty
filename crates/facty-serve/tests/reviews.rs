//! The review screens: what a person reads, and the words they read it in.

use laravel::testing::prelude::*;

use app::reviews;
use facty_gate::{Check, Decision};
use facty_store::review::{ReviewRecord, ReviewStore};

fn decision(verdict: &str, reasons: &[&str]) -> Decision {
    Decision {
        verdict: verdict.into(),
        reasons: reasons.iter().map(|r| r.to_string()).collect(),
        summary: "Blocked: the pull request's tests assert nothing.".into(),
        checks: vec![
            Check {
                rule: "hollow-test".into(),
                fired: true,
                detail: "no assertion added in tests/test_order.py".into(),
                evaluated: true,
            },
            Check {
                rule: "unparseable-changeset".into(),
                fired: false,
                detail: String::new(),
                evaluated: true,
            },
            // Not in the reason registry: the screen must still name it in
            // prose rather than printing a machine code as the heading.
            Check {
                rule: "made-up-rule".into(),
                fired: false,
                detail: String::new(),
                evaluated: true,
            },
        ],
        trace: vec!["diff: 2 files changed".into()],
        calls: 3,
        tokens: 1200,
        ..Default::default()
    }
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-serve-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn seed(root: &std::path::Path, number: u64, verdict: &str, reasons: &[&str]) {
    ReviewStore::open(root)
        .save(
            &ReviewRecord {
                repo: "facty-dev/facty".into(),
                number,
                head: Some("a1b2c3d4e5".into()),
                experiment: Some("EXP-1".into()),
                at: "2026-12-11T09:14:07Z".into(),
                decision: decision(verdict, reasons),
            },
            Some("diff --git a/x b/x\n"),
        )
        .expect("seed");
}

#[test]
fn the_card_names_every_reason_in_plain_words() {
    let root = scratch("card");
    seed(&root, 42, "blocked", &["hollow-test"]);

    let card = reviews::card(&root, "facty-dev-facty", 42).expect("card");

    assert_eq!(card.row.verdict, "blocked");
    assert_eq!(card.row.tone, "bad");
    assert_eq!(card.row.key, "facty-dev-facty");
    assert_eq!(card.row.head, "a1b2c3d", "the commit is shown short");
    assert_eq!(card.row.reasons.len(), 1);
    assert_eq!(card.row.reasons[0].title, "The pull request's tests assert nothing");
    assert!(
        card.row.reasons[0].remedy.contains("Add real assertions"),
        "the remedy tells a person what to do: {:?}",
        card.row.reasons[0].remedy
    );
    assert_eq!(card.diff.as_deref(), Some("diff --git a/x b/x\n"));
    assert_eq!(card.calls, 3);
}

/// A check that did not fire must read as the claim that held. Repeating the
/// failure phrasing with the word "clean" beside it tells a reader the opposite
/// of what happened.
#[test]
fn a_check_that_did_not_fire_reads_as_the_claim_that_held() {
    let root = scratch("held");
    seed(&root, 11, "ready", &[]);

    let card = reviews::card(&root, "facty-dev-facty", 11).expect("card");
    let clean = card
        .checks
        .iter()
        .find(|check| check.title == "The changeset does not parse")
        .expect("the parse check is listed");

    assert!(!clean.fired);
    assert_eq!(clean.title, "The changeset does not parse");
    assert_eq!(
        clean.held, "Changeset parses",
        "a clean row states what held, not what would have failed"
    );
}

#[test]
fn a_rule_outside_the_registry_is_named_in_prose_not_as_a_code() {
    let root = scratch("unregistered");
    seed(&root, 7, "ready", &[]);

    let card = reviews::card(&root, "facty-dev-facty", 7).expect("card");
    let unknown = card
        .checks
        .iter()
        .find(|c| c.title.contains("made-up-rule"))
        .expect("the unregistered check is still listed");

    assert!(
        unknown.title.starts_with("Unregistered check"),
        "a slug must never be the primary name: {}",
        unknown.title
    );
}

#[test]
fn the_three_verdicts_carry_three_treatments() {
    let root = scratch("tones");
    for (number, verdict, tone) in [(1, "ready", "ok"), (2, "blocked", "bad"), (3, "unproven", "warn")] {
        seed(&root, number, verdict, &[]);
        assert_eq!(reviews::card(&root, "facty-dev-facty", number).unwrap().row.tone, tone);
    }
}

#[test]
fn the_list_is_newest_first() {
    let root = scratch("order");
    for (number, at) in [
        (1, "2026-12-09T08:00:00Z"),
        (2, "2026-12-11T09:14:07Z"),
        (3, "2026-12-10T12:00:00Z"),
    ] {
        ReviewStore::open(&root)
            .save(
                &ReviewRecord {
                    repo: "facty-dev/facty".into(),
                    number,
                    head: None,
                    experiment: None,
                    at: at.into(),
                    decision: decision("ready", &[]),
                },
                None,
            )
            .unwrap();
    }

    let rows = reviews::list(&root).expect("list");
    let order: Vec<u64> = rows.iter().map(|r| r.number).collect();
    assert_eq!(order, vec![2, 3, 1]);
    assert_eq!(rows[0].head, "—", "a record with no commit says so");
}

/// The list must render whatever the checkout holds. Asserting the empty state
/// here would make the test depend on `.facty/reviews/` being clean on the
/// machine that runs it, which is local state rather than a contract.
#[laravel::test]
async fn the_review_list_renders(app: Application) {
    app.get("/reviews")
        .await
        .assert_ok()
        .assert_see("Reviews")
        .assert_see("Every pull request the gate has judged");
}

#[laravel::test]
async fn the_review_api_answers_with_a_count(app: Application) {
    let response = app.get("/api/reviews").await;
    response.assert_ok();
    let body = response.json();
    assert!(
        body["count"].is_u64(),
        "the index reports how many reviews it holds: {body}"
    );
}

/// An exemption the ontology records rides beside the verdict as an explanation,
/// with the pull request that shows it in use — and never among the reasons,
/// which are what the rules decided.
#[tokio::test]
async fn an_exemption_explains_the_review_without_joining_the_reasons() {
    let root = scratch("explained");
    let mut record = ReviewRecord {
        repo: "facty-dev/facty".into(),
        number: 43,
        head: None,
        experiment: None,
        at: "2026-12-11T09:14:07Z".into(),
        decision: decision("blocked", &["hollow-test"]),
    };
    record.decision.explanations = vec![facty_gate::Explanation {
        claim: "docs-only changes are merged without tests".into(),
        source: "PR #7529 (Readme.md only)".into(),
    }];
    ReviewStore::open(&root)
        .save(&record, None)
        .expect("seed an explained review");

    let card = reviews::card(&root, "facty-dev-facty", 43).expect("card");
    assert_eq!(card.explanations.len(), 1);
    assert_eq!(
        card.row.reasons.len(),
        1,
        "the reason is still the rule's, not the exemption's"
    );

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/reviews/facty-dev-facty/43")
        .await
        .assert_ok()
        .assert_see("What this repository already lets through")
        .assert_see("PR #7529");
}
