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
