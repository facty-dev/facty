//! A resemblance reaching a decision, and what the gate does with it.
//!
//! ADR-0033's first trap is treating a similarity as a confidence. The guard is in
//! `facty_gate::prior::admit`, and this proves it is load-bearing rather than a helper
//! nobody called: a decision given a `cosine_similarity` fact refuses it by name in the
//! trace, and a decision given a legal prior reads it.

use std::path::PathBuf;

use facty_gate::Ontology;
use facty_gate::prior::{self, Neighbour, NeighbourSet};
use facty_model::{Fact, Values};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("facty-prior-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("evidence")).expect("scratch");
    dir
}

/// A patch with one code file and one test that asserts something: enough that the
/// mechanical layer can reach a verdict without sensing.
fn case(name: &str) -> PathBuf {
    let root = scratch(name);
    std::fs::write(
        root.join("evidence/diff.patch"),
        "diff --git a/src/lib.rs b/src/lib.rs\n\
         --- a/src/lib.rs\n\
         +++ b/src/lib.rs\n\
         @@ -1,1 +1,2 @@\n\
          pub fn a() {}\n\
         +pub fn b() {}\n\
         diff --git a/tests/lib.rs b/tests/lib.rs\n\
         --- a/tests/lib.rs\n\
         +++ b/tests/lib.rs\n\
         @@ -1,1 +1,2 @@\n\
          #[test]\n\
         +fn b_works() { assert!(true); }\n",
    )
    .expect("patch");
    root
}

fn ontology() -> Ontology {
    Ontology {
        repo: "demo".into(),
        source: facty_gate::SourceTree {
            path_pattern: "src/**".into(),
            language: "rust".into(),
        },
        tests: facty_gate::TestTree {
            path_pattern: "tests/**".into(),
            framework: "cargo test".into(),
            assertion_tokens: vec!["assert!".into()],
            ..Default::default()
        },
        ..Default::default()
    }
}

fn a_score() -> Fact {
    Fact {
        id: "knn:score:DEMO-1".into(),
        kind: Some("similarity".into()),
        subject: "DEMO-1".into(),
        predicate: "cosine_similarity".into(),
        values: Values {
            value_num: Some(0.93),
            ..Values::default()
        },
        confidence: Some(1.0),
        source: Some("knn@test-embed k=10 index=sha256:x".into()),
        observed_at: None,
    }
}

fn a_prior(subject: &str) -> Fact {
    let set = NeighbourSet {
        subject: subject.into(),
        method: "knn@test-embed".into(),
        index: "sha256:x".into(),
        k: 2,
        neighbours: vec![
            Neighbour {
                work: "o/r#1".into(),
                outcome: "merged".into(),
                settled_by: "merge".into(),
                distance: 0.1,
            },
            Neighbour {
                work: "o/r#2".into(),
                outcome: "blocked".into(),
                settled_by: "person".into(),
                distance: 0.2,
            },
        ],
    };
    prior::fact(&set, &prior::prior(&set).expect("a legal set"))
}

/// The guard, through the whole gate: the score is named in the trace and never reaches
/// a rule.
#[test]
fn a_similarity_is_refused_by_the_decision_that_was_given_it() {
    let dir = case("refused");
    let decision = facty_gate::decide(&dir, &ontology(), None, &[a_score()]).expect("a decision");
    let trace = decision.trace.join("\n");
    assert!(
        trace.contains("cosine_similarity") && trace.contains("is not a rate"),
        "the refusal names what was offered: {trace}"
    );
    assert!(
        trace.contains("knn:score:DEMO-1"),
        "and which fact carried it: {trace}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A legal prior passes the same guard, so the refusal is about the shape of the number
/// and not about priors in general.
#[test]
fn a_legal_prior_passes_the_guard() {
    let dir = case("accepted");
    let decision =
        facty_gate::decide(&dir, &ontology(), None, &[a_prior("DEMO-1")]).expect("a decision");
    let trace = decision.trace.join("\n");
    assert!(
        !trace.contains("is not a rate"),
        "nothing was refused: {trace}"
    );
    assert!(
        prior::validate(&a_prior("DEMO-1")).is_ok(),
        "and the fact itself validates"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A rate that names no sample is refused the same way, because a number without a
/// reference class is the thing ADR-0031 forbids.
#[test]
fn a_rate_with_no_sample_is_refused_by_the_decision() {
    let dir = case("no-sample");
    let mut bare = a_prior("DEMO-1");
    bare.id = "knn:prior:bare".into();
    bare.source = Some("knn@test-embed".into());
    let decision = facty_gate::decide(&dir, &ontology(), None, &[bare]).expect("a decision");
    let trace = decision.trace.join("\n");
    assert!(trace.contains("names no sample"), "{trace}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The ordering rule the whole stage rests on: a resemblance may order a question and
/// never eliminate a hypothesis.
#[test]
fn only_direct_evidence_may_eliminate() {
    use facty_gate::judgment::Class;
    let classes = [
        Class::Direct,
        Class::Corroborated,
        Class::Expert,
        Class::Custom,
        Class::Hearsay,
    ];
    let eliminating: Vec<&str> = classes
        .into_iter()
        .filter(|class| class.may_eliminate())
        .map(Class::name)
        .collect();
    assert_eq!(eliminating, ["direct"]);
}
