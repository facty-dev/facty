//! The deterministic sensor's contract: analyzer JSON becomes artifact facts.
//!
//! The fixtures are captured from a real run (`pmat 3.47.1` over the FastAPI
//! checkout in `.cache/replay`), trimmed to a few violations and to the keys
//! the adapter reads: the per-file array and the hotspot list are dropped
//! because nothing here consults them. What remains is verbatim analyzer
//! output, so a shape change shows up here rather than in production.
//!
//! What these tests protect, in order of what would hurt most:
//!
//! - A subject is repo-relative, because an absolute path would bake a machine
//!   name into an artifact that has to replay elsewhere.
//! - Two runs over the same evidence produce byte-identical facts, because a
//!   sensor that reads a clock cannot be replayed.
//! - A missing analyzer is an error, never a clean result. Silence and
//!   cleanliness must not look the same to a rule.

use std::path::{Path, PathBuf};

use facty_gate::pmat::{Pmat, facts_from_complexity, facts_from_satd};

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/pmat")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn root() -> &'static Path {
    Path::new("/tmp/pmat-fixture-root")
}

#[test]
fn complexity_json_becomes_one_census_fact_and_one_fact_per_violation() {
    let facts = facts_from_complexity(
        root(),
        &fixture("complexity.json"),
        "pmat 3.47.1 complexity",
    )
    .expect("parse");

    assert_eq!(facts.len(), 4, "one census plus three violations");
    let census = &facts[0];
    assert_eq!(census.kind.as_deref(), Some("sensor-census"));
    assert_eq!(census.predicate, "analysed_files");
    assert_eq!(census.values.value_num, Some(54.0));

    let first = &facts[1];
    assert_eq!(first.kind.as_deref(), Some("complexity"));
    assert_eq!(first.subject, "_body_limit.py#get_body_limit_error");
    assert_eq!(first.predicate, "cognitive");
    assert_eq!(first.values.value_num, Some(18.0));
    assert_eq!(first.confidence, Some(1.0));
    assert_eq!(first.source.as_deref(), Some("pmat 3.47.1 complexity"));
    assert!(first.observed_at.is_none(), "a clock would break replay");
}

#[test]
fn no_subject_carries_a_machine_path_or_a_dot_slash() {
    let facts = facts_from_complexity(root(), &fixture("complexity.json"), "s").expect("parse");
    for fact in &facts {
        assert!(!fact.subject.starts_with('/'), "{}", fact.subject);
        assert!(!fact.subject.starts_with("./"), "{}", fact.subject);
        assert!(!fact.id.contains("/tmp/"), "{}", fact.id);
    }
}

#[test]
fn the_same_evidence_produces_byte_identical_facts() {
    let once =
        facts_from_complexity(root(), &fixture("complexity.json"), "pmat 3.47.1").expect("one");
    let twice =
        facts_from_complexity(root(), &fixture("complexity.json"), "pmat 3.47.1").expect("two");
    assert_eq!(
        serde_json::to_string(&once).unwrap(),
        serde_json::to_string(&twice).unwrap()
    );
}

#[test]
fn a_rule_this_build_does_not_know_yields_no_fact() {
    let json = r#"{"summary":{"total_files":1},"violations":[
        {"rule":"halstead-volume","file":"./a.py","function":"f","value":900}
    ]}"#;
    let facts = facts_from_complexity(root(), json, "s").expect("parse");
    assert_eq!(facts.len(), 1, "only the census fact");
    assert_eq!(facts[0].predicate, "analysed_files");
}

#[test]
fn satd_carries_its_census_and_the_debt_kind() {
    let facts = facts_from_satd(root(), &fixture("satd.json"), "pmat 3.47.1 satd").expect("parse");

    let predicates: Vec<_> = facts.iter().map(|f| f.predicate.as_str()).collect();
    assert_eq!(
        predicates,
        ["analysed_files", "unread_files", "debt", "debt", "debt"]
    );
    assert_eq!(facts[0].values.value_num, Some(53.0));
    assert_eq!(facts[1].values.value_num, Some(1.0), "one file not read");
    assert_eq!(facts[2].subject, "_compat/shared.py:187");
    assert_eq!(facts[2].values.value_string.as_deref(), Some("Requirement"));
}

#[test]
fn output_without_a_violations_array_is_an_error_not_an_empty_success() {
    let json = r#"{"summary":{"total_files":3}}"#;
    let err = facts_from_complexity(root(), json, "s").expect_err("must fail");
    assert!(format!("{err}").contains("violations"), "{err}");
}

#[test]
fn a_missing_binary_is_unavailable_and_produces_no_facts() {
    let pmat = Pmat::with_bin("/nonexistent/pmat-for-tests");
    assert!(!pmat.available(), "no version means no sensor");
    let err = pmat
        .complexity_facts(root())
        .expect_err("must fail without a binary");
    assert!(format!("{err}").contains("not runnable"), "{err}");
}
