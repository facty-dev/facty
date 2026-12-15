//! Carrying out a real verdict's order.
//!
//! The unit tests in `facty_gate::order` prove the executor's rules. These prove the
//! join: an order derived from an actual gate decision, bound to a pull request, and
//! carried out twice — once per process, with only the log on disk in between, which
//! is exactly how two CI runs meet.

use std::path::PathBuf;

use facty_gate::judgment::{bind_target, licences};
use facty_gate::order::{Actions, CompletionLog, Outcome, execute};
use facty_gate::{Ontology, SenseCache, decide};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A forge that remembers, and can be handed across "runs".
#[derive(Default)]
struct Memory {
    comments: Vec<String>,
    labels: Vec<String>,
}

impl Actions for Memory {
    fn comment(&mut self, _target: &str, body: &str) -> Result<(), String> {
        self.comments.push(body.to_string());
        Ok(())
    }
    fn label(&mut self, _target: &str, label: &str) -> Result<(), String> {
        self.labels.push(label.to_string());
        Ok(())
    }
    fn merge(&mut self, _target: &str) -> Result<(), String> {
        Ok(())
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-order-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

/// The exit criterion, on a verdict the gate actually reached: two runs, one
/// comment, and the second says why it did nothing.
#[test]
fn a_real_verdicts_order_is_carried_out_once_across_two_runs() {
    let onto = Ontology::load(&repo_root().join(".facty/ontologies/facty-dev-facty.corpus.json"))
        .expect("load ontology");
    let cache = SenseCache::new(&repo_root().join("tests/gate-corpus/.cache-rs"));
    let case = repo_root().join("tests/gate-corpus/01-clean-feature");
    let mut decision = decide(&case, &onto, Some(&cache), &[]).expect("decide");
    bind_target(&mut decision, "facty-dev/facty#51");

    assert_eq!(decision.verdict, "ready");
    assert_eq!(
        decision
            .order
            .iter()
            .map(|element| element.verb.as_str())
            .collect::<Vec<_>>(),
        vec!["comment", "add_label", "recommend_merge"],
        "a pass says it, labels it, and recommends the merge"
    );

    let dir = scratch("two-runs");
    let log_path = dir.join("order.jsonl");
    let body = "the judgment document";

    // Run one: a fresh process, an empty log.
    let mut forge = Memory::default();
    let mut log = CompletionLog::open(&log_path);
    let first = execute(
        &decision.order,
        &licences(),
        &mut forge,
        &mut log,
        body,
        "t0",
    );
    assert_eq!(
        first.iter().map(|r| r.outcome).collect::<Vec<_>>(),
        vec![Outcome::Done, Outcome::Done, Outcome::Done]
    );
    assert_eq!(forge.comments.len(), 1);
    assert_eq!(forge.labels, vec!["facty:ready"]);

    // Run two: another process. All it has is the log.
    let mut forge = Memory::default();
    let mut log = CompletionLog::open(&log_path);
    let second = execute(
        &decision.order,
        &licences(),
        &mut forge,
        &mut log,
        body,
        "t1",
    );
    assert_eq!(
        second.iter().map(|r| r.outcome).collect::<Vec<_>>(),
        vec![Outcome::Skipped, Outcome::Skipped, Outcome::Skipped],
        "the second run repeats nothing"
    );
    assert_eq!(
        second[0].detail, "already done: an earlier run performed this element",
        "and says so in words"
    );
    assert!(forge.comments.is_empty(), "one comment, not two");
    assert!(forge.labels.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

/// A verdict that blocks still speaks, and still does not recommend a merge.
#[test]
fn a_blocking_verdict_orders_a_comment_and_a_label_and_no_recommendation() {
    let onto = Ontology::load(&repo_root().join(".facty/ontologies/facty-dev-facty.corpus.json"))
        .expect("load ontology");
    let case = repo_root().join("tests/gate-corpus/02-hollow-test");
    let mut decision = decide(&case, &onto, None, &[]).expect("decide");
    bind_target(&mut decision, "facty-dev/facty#52");

    let verbs: Vec<&str> = decision
        .order
        .iter()
        .map(|element| element.verb.as_str())
        .collect();
    assert_eq!(verbs, vec!["comment", "add_label"]);
    assert_eq!(
        decision.order[1].params.get("label").map(String::as_str),
        Some("facty:blocked")
    );

    let dir = scratch("blocked");
    let mut forge = Memory::default();
    let mut log = CompletionLog::open(&dir.join("order.jsonl"));
    execute(
        &decision.order,
        &licences(),
        &mut forge,
        &mut log,
        "body",
        "t0",
    );
    assert_eq!(forge.labels, vec!["facty:blocked"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An element that needs a licence the pack does not hold is refused, and the
/// licensed elements in the same order are still performed: a refusal is per
/// element, not per order.
#[test]
fn an_unlicensed_element_is_refused_and_the_rest_of_the_order_still_runs() {
    let order = vec![
        element("comment", "pack:review-gate", "k-comment"),
        // the element a policy layer would add, licensed here by a pack that cannot
        element("merge", "pack:review-gate", "k-merge"),
    ];

    let mut forge = Memory::default();
    let mut log = CompletionLog::in_memory();
    let records = execute(&order, &licences(), &mut forge, &mut log, "body", "t0");

    assert_eq!(records[0].outcome, Outcome::Done);
    assert_eq!(records[1].outcome, Outcome::Blocked);
    assert!(
        records[1].detail.contains("policy or constitution"),
        "{}",
        records[1].detail
    );
    assert_eq!(forge.comments.len(), 1, "the licensed element still ran");
}

fn element(verb: &str, licence: &str, key: &str) -> facty_gate::judgment::OrderElement {
    facty_gate::judgment::OrderElement {
        verb: verb.into(),
        target: "facty-dev/facty#53".into(),
        reason: "the change is ready".into(),
        licence: licence.into(),
        idempotency_key: key.into(),
        ..Default::default()
    }
}
