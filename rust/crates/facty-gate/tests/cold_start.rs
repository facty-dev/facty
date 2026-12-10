//! Cold start: an ontology induced from the repo tree alone must reproduce
//! the decisions the hand-authored ontology makes on the repo's own gate
//! corpus. No `.facty/ontologies` file, no research step — tree observation
//! only.

use std::path::PathBuf;

use facty_gate::{decide, induce_ontology};

#[derive(Debug, serde::Deserialize)]
struct Expected {
    case: String,
    verdict: String,
    reasons: Vec<String>,
    summary: String,
}

#[test]
fn induced_ontology_reproduces_the_hand_authored_decisions() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let ontology = induce_ontology(&repo).expect("induce ontology");
    let fixture: Vec<Expected> =
        serde_json::from_str(include_str!("fixtures/gate-corpus-mechanical.json"))
            .expect("fixture");

    let mut failures = Vec::new();
    for expected in fixture {
        let case = repo.join("tests/gate-corpus").join(&expected.case);
        let decision = decide(&case, &ontology, None).expect("decide");
        let same = decision.verdict == expected.verdict
            && decision.reasons == expected.reasons
            && decision.summary == expected.summary;
        if !same {
            failures.push(format!(
                "{}: got {}/{}/{:?}, expected {}/{}/{:?}",
                expected.case,
                decision.verdict,
                decision.reasons.join(","),
                decision.summary,
                expected.verdict,
                expected.reasons.join(","),
                expected.summary
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "cold-start mismatch:\n{}",
        failures.join("\n")
    );
}

#[test]
fn observation_sees_the_repo() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let observed = facty_gate::observe(&repo).expect("observe");
    assert!(observed.code_files > 0);
    assert!(observed.test_frameworks.iter().any(|f| f == "pytest"));
    assert!(
        observed
            .conventions
            .iter()
            .any(|c| c.ends_with("AGENTS.md"))
    );
    assert!(observed.has_git);
}

#[test]
fn drift_flags_a_stale_ontology_and_a_fresh_one_has_none() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let stale = facty_gate::Ontology {
        repo: "facty".into(),
        source: facty_gate::SourceTree {
            path_pattern: "src/**".into(),
            language: "python".into(),
        },
        tests: facty_gate::TestTree {
            path_pattern: "tests/**".into(),
            extra_patterns: Vec::new(),
            framework: "pytest".into(),
            assertion_tokens: vec!["assert ".into()],
        },
        config: facty_gate::ConfigTree::default(),
        other: Vec::new(),
    };
    let report = facty_gate::drift(&stale, &repo).expect("drift");
    assert!(
        report.unmatched_code.iter().any(|p| p.starts_with("rust/")),
        "{:?}",
        report.unmatched_code
    );
    assert!(report.new_top_level.contains(&"rust".to_string()));

    let fresh = facty_gate::induce_ontology(&repo).expect("induce");
    let clean = facty_gate::drift(&fresh, &repo).expect("drift");
    assert!(
        clean.unmatched_code.is_empty(),
        "{:?}",
        clean.unmatched_code
    );
    assert!(
        clean.unmatched_tests.is_empty(),
        "{:?}",
        clean.unmatched_tests
    );
    assert!(clean.new_top_level.is_empty(), "{:?}", clean.new_top_level);
}
