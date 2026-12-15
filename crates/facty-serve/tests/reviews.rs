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

/// The card is the document, section by section, in the order a judgment reads.
///
/// This is the third rendering ADR-0035 §8 names: the comment, the command line and
/// this page read one `Decision` and must not disagree about what was decided.
#[test]
fn the_card_is_the_documents_ten_sections_in_order() {
    let root = scratch("card");
    seed(&root, 42, "blocked", &["hollow-test"]);

    let card = reviews::card(&root, "facty-dev-facty", 42).expect("card");

    assert_eq!(card.row.verdict, "blocked");
    assert_eq!(card.row.tone, "bad");
    assert_eq!(card.row.key, "facty-dev-facty");
    assert_eq!(card.row.head, "a1b2c3d", "the commit is shown short");
    assert!(
        card.row.reasons.is_empty(),
        "the headline already says what the one reason says, so the row does not repeat it"
    );
    // Nothing is lost: the reason is still in the record, and the registry still says
    // what to do about it. The row is where a list is rendered, not the only place the
    // claim exists.
    assert!(
        card.row
            .remedies
            .iter()
            .any(|remedy| remedy.contains("Add real assertions")),
        "the remedy is available from the record"
    );
    assert_eq!(card.diff.as_deref(), Some("diff --git a/x b/x\n"));

    let keys: Vec<&str> = card.sections.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "summary",
            "findings",
            "issues",
            "analysis",
            "credibility",
            "authorities",
            "verdict",
            "order",
            "costs",
            "trace"
        ],
        "the ten sections, in the order a judgment reads"
    );
    // Every section answers the question a reader arrives with, and an empty one
    // still says it is empty.
    assert!(card.sections.iter().all(|s| !s.question.is_empty()));
    assert!(card.sections.iter().all(|s| !s.empty.is_empty()));
    // The verdict carries the remedy, so a reader who is told no is told what would
    // change it.
    let verdict = card.sections.iter().find(|s| s.key == "verdict").unwrap();
    assert!(
        verdict
            .lines
            .iter()
            .any(|line| line.text.contains("Add real assertions")),
        "the remedy is in the verdict: {:?}",
        verdict.lines.iter().map(|l| &l.text).collect::<Vec<_>>()
    );
    // And what it cost is the document's, not a second count on the page.
    let costs = card.sections.iter().find(|s| s.key == "costs").unwrap();
    assert!(
        costs
            .lines
            .iter()
            .any(|line| line.text.contains("3 claims were read from the model")),
        "{:?}",
        costs.lines.iter().map(|l| &l.text).collect::<Vec<_>>()
    );
}

/// A claim that held reads as the claim that held, and says so at a glance.
/// Repeating the failure phrasing with the word "clean" beside it tells a reader
/// the opposite of what happened.
#[test]
fn a_claim_that_held_reads_as_the_claim_that_held() {
    let root = scratch("held");
    seed(&root, 11, "ready", &[]);

    let card = reviews::card(&root, "facty-dev-facty", 11).expect("card");
    let issues = card.sections.iter().find(|s| s.key == "issues").unwrap();
    let line = issues
        .lines
        .iter()
        .find(|line| line.text.starts_with("Changeset parses"))
        .expect("the parse claim is listed");

    assert_eq!(
        line.text, "Changeset parses — held",
        "a clean row states what held, not what would have failed"
    );
    assert_eq!(line.tone, "held", "and a page can colour it");
}

/// A record that names a reason the registry has never heard of is a record from an
/// older gate. The page still has to name it in prose, with the slug as a
/// parenthetical trace key rather than as the sentence (AGENTS.md rule 10).
#[test]
fn a_reason_outside_the_registry_is_named_in_prose_not_as_a_code() {
    let root = scratch("unregistered");
    seed(&root, 7, "blocked", &["made-up-rule"]);

    let card = reviews::card(&root, "facty-dev-facty", 7).expect("card");
    let verdict = card.sections.iter().find(|s| s.key == "verdict").unwrap();
    let unknown = verdict
        .lines
        .iter()
        .find(|line| line.text.contains("made-up-rule"))
        .unwrap_or_else(|| {
            panic!(
                "the unregistered reason is still named: {:?}",
                verdict.lines.iter().map(|l| &l.text).collect::<Vec<_>>()
            )
        });

    assert!(
        unknown.text.starts_with("An unregistered check"),
        "a slug must never be the primary name: {}",
        unknown.text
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

/// A page whose counts come from a projection the request cannot see is not a
/// page showing zeros: it says the artifacts have never been projected, and the
/// note is a warning rather than a fact about the repository.
///
/// The projection itself is proved in `tests/projection.rs`, against real rows.
/// What this test pins is the page's honesty: with records on disk and no rows to
/// count, an empty table must not appear at all.
#[laravel::test]
async fn a_page_with_an_unprojected_checkout_says_so_instead_of_showing_zeros(_app: Application) {
    let root = scratch("unprojected");
    seed(&root, 71, "blocked", &["hollow-test"]);
    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();

    let response = app.get("/reviews").await;
    response.assert_ok().assert_see("have never been projected");
    let body = response.text();
    assert!(
        !body.contains("What the gate keeps refusing"),
        "an empty projection must not render as a table of zeroes"
    );
    assert!(
        !body.contains("What the gate has been finding"),
        "no findings have been counted, so none are shown"
    );
    let _ = std::fs::remove_dir_all(&root);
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
    let verdict = card.sections.iter().find(|s| s.key == "verdict").unwrap();
    assert!(
        verdict
            .lines
            .iter()
            .any(|line| line.text.contains("docs-only changes are merged without tests")),
        "the exemption is explained in the verdict: {:?}",
        verdict.lines.iter().map(|l| &l.text).collect::<Vec<_>>()
    );
    assert!(
        card.row
            .reasons
            .iter()
            .all(|reason| !reason.title.contains("docs-only")),
        "the exemption never joins the reasons, which are what the rules decided"
    );
    assert_eq!(
        card.row.remedies.len(),
        1,
        "the rule's remedy is still carried, printed chip or not"
    );

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/reviews/facty-dev-facty/43")
        .await
        .assert_ok()
        // The exemption is explained where a reader looks for the verdict, in the
        // document's own words, and it says what it does not do.
        .assert_see("docs-only changes are merged without tests")
        .assert_see("It explains the verdict; it does not decide it.");
}

/// The rendered page: ten numbered sections, a map to them, and each line marked
/// with how it came out. This is the surface an operator reads without opening the
/// pull request, so what it shows is the whole claim.
#[laravel::test]
async fn the_page_renders_the_document_section_by_section(_app: Application) {
    let root = scratch("page-document");
    seed(&root, 51, "blocked", &["hollow-test"]);

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/reviews/facty-dev-facty/51")
        .await
        .assert_ok()
        // the map, then the sections
        .assert_see("doc-jump")
        .assert_see("What I found")
        .assert_see("What I had to decide")
        .assert_see("The reasoning")
        .assert_see("What follows")
        .assert_see("What the system did")
        // each section keeps the question it answers
        .assert_see("The claims that had to hold")
        // and each line says how it came out, in a way colour is not needed for
        .assert_see("tone-held")
        .assert_see("tone-failed");
}

/// A verdict recorded before the document had sections still opens as a document.
/// The page derives the presentation and never the verdict, so an old record reads
/// rather than re-deciding itself.
#[test]
fn a_record_from_before_the_sections_still_reads() {
    let root = scratch("legacy");
    // `decision()` builds the record the way the pre-section gate wrote it: checks
    // and reasons, no sections.
    seed(&root, 52, "blocked", &["hollow-test"]);
    let stored = ReviewStore::open(&root).read("facty-dev/facty", 52).expect("read");
    assert!(
        stored.decision.has_no_sections(),
        "the fixture is a record from before the sections"
    );

    let card = reviews::card(&root, "facty-dev-facty", 52).expect("card");
    assert_eq!(card.sections.len(), 10);
    assert_eq!(
        card.row.verdict, "blocked",
        "the recorded verdict is untouched by the rendering"
    );
}

/// What a run did about the order is on the page beside it. "The comment recommends
/// a merge" and "a comment was posted" are different claims, and an operator checks
/// the second one.
#[laravel::test]
async fn the_page_shows_what_a_run_performed(_app: Application) {
    let root = scratch("performed");
    seed(&root, 53, "ready", &[]);
    let dir = ReviewStore::open(&root).dir("facty-dev/facty", 53);
    let log = facty_gate::order::Record {
        verb: "comment".into(),
        target: "facty-dev/facty#53".into(),
        outcome: facty_gate::order::Outcome::Done,
        severity: facty_gate::order::Severity::Harmless,
        detail: "commented".into(),
        idempotency_key: "k".into(),
        at: "2026-12-11T09:15:00Z".into(),
    };
    std::fs::write(
        dir.join("order.jsonl"),
        format!("{}\n", serde_json::to_string(&log).unwrap()),
    )
    .expect("write the log");

    let card = reviews::card(&root, "facty-dev-facty", 53).expect("card");
    assert_eq!(card.actions.len(), 1);
    assert_eq!(card.actions[0].outcome, "done");
    assert_eq!(card.performed, 1);
    assert!(
        card.actions[0].licence.starts_with("pack:"),
        "the licence is the order's, not the log's: {}",
        card.actions[0].licence
    );
    assert_eq!(card.actions_note, None, "a performed order explains itself");

    let app = app::testing::configure()
        .with_env("FACTY_ROOT", root.to_str().unwrap())
        .create();
    app.get("/reviews/facty-dev-facty/53")
        .await
        .assert_ok()
        .assert_see("What the system did")
        .assert_see("commented")
        .assert_see("pack:review-gate");
}

/// A verdict whose order nothing has performed says so, and says why, rather than
/// leaving a blank where an operator expects an answer.
#[test]
fn an_order_nothing_performed_says_so() {
    let root = scratch("unperformed");
    seed(&root, 54, "blocked", &["hollow-test"]);

    let card = reviews::card(&root, "facty-dev-facty", 54).expect("card");
    assert!(card.actions.is_empty());
    assert_eq!(card.performed, 0);
    let note = card.actions_note.expect("the page explains the blank");
    assert!(
        note.contains("not asked to comment") || note.contains("carries no order"),
        "{note}"
    );
}

/// A row is one line of a list, so a reason the headline already states in full is not
/// printed again beside it. The record keeps the full set; the row does not repeat it.
#[test]
fn a_row_does_not_repeat_a_reason_its_headline_states() {
    let root = scratch("no-repeat");
    seed(&root, 80, "blocked", &["hollow-test"]);
    let rows = reviews::list(&root).expect("list");
    let row = rows.first().expect("a row");

    // The seeded summary already says the tests assert nothing, in the registry's words.
    assert!(
        row.headline.contains("tests assert nothing"),
        "the fixture says it in the headline: {}",
        row.headline
    );
    assert!(
        row.reasons.is_empty(),
        "and the row does not say it again: {:?}",
        row.reasons.iter().map(|r| &r.title).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A reason the headline does not mention is kept, because the row is where a reader
/// learns there was more than one.
#[test]
fn a_row_keeps_a_reason_its_headline_does_not_mention() {
    let root = scratch("keep-reason");
    ReviewStore::open(&root)
        .save(
            &ReviewRecord {
                repo: "facty-dev/facty".into(),
                number: 81,
                head: Some("a1b2c3d4e5".into()),
                experiment: None,
                at: "2026-12-15T04:00:00Z".into(),
                decision: Decision {
                    verdict: "blocked".into(),
                    reasons: vec!["hollow-test".into(), "untested-change".into()],
                    summary: "Blocked: the pull request's tests assert nothing.".into(),
                    ..Default::default()
                },
            },
            None,
        )
        .expect("seed");
    let rows = reviews::list(&root).expect("list");
    let titles: Vec<&str> = rows[0].reasons.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["A changed symbol no test reaches"], "the other one survives");
    let _ = std::fs::remove_dir_all(&root);
}
